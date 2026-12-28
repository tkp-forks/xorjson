// SPDX-License-Identifier: MPL-2.0
// Copyright ijl (2020-2026)

use super::byteswriter::MINIMUM_RESERVE;
use crate::serialize::{
    datetime::{write_date, write_datetime, write_time},
    error::SerializeError,
    fragment::serialize_fragment,
    non_str::pyobject_to_string,
    num::{serialize_float, serialize_int},
    numpy::{NumpyArray, NumpyScalar, PyArrayError},
    obtype::ObType,
    obtype::{pyobject_to_obtype_likely, pyobject_to_obtype_unlikely},
    state::SerializerState,
    uuid::write_uuid,
    writer::{BytesWriter, JsonWriter, WriteFormatter},
};
use crate::typeref::{
    DATACLASS_FIELDS_STR, DICT_STR, FIELD_TYPE, FIELD_TYPE_STR, SLOTS_STR, TRUE, VALUE_STR,
};

use crate::opt::{
    APPEND_NEWLINE, NON_STR_KEYS, NOT_PASSTHROUGH, PASSTHROUGH_DATETIME, SORT_KEYS,
    SORT_OR_NON_STR_KEYS, STRICT_INTEGER,
};
use core::ptr::NonNull;

use crate::ffi::{
    BorrowedPyRef, OwnedPyRef, Py_DECREF, Py_REFCNT, PyBoolRef, PyDateRef, PyDateTimeRef,
    PyDictIterator, PyDictRef, PyErr_Clear, PyFloatRef, PyFragmentRef, PyIntRef, PyListRef,
    PyObject, PyObject_GetAttr, PyObject_Type, PyObject_Vectorcall, PyStrRef, PyStrSubclassRef,
    PyTimeRef, PyTupleIterator, PyTupleRef, PyTypeRef, PyUuidRef, PyVectorcall_NARGS,
};

// A bulk estimate. The writer also reserves space before each value.
const PER_ITEM_RESERVE: usize = 8;

#[cold]
#[inline(never)]
pub(crate) fn format_default_unserializable(ptr: *mut PyObject) -> PyStrRef {
    unsafe {
        let mut msg = String::from("Type is not JSON serializable: ");
        let name = core::ffi::CStr::from_ptr((*PyObject_Type(ptr)).tp_name).to_string_lossy();
        msg.push_str(name.as_ref());

        PyStrRef::from_str(&msg)
    }
}

enum DictOption {
    Generic,
    NonStr,
    Sorted,
}

impl DictOption {
    fn from_state(state: SerializerState) -> Self {
        if state.is_disabled(SORT_OR_NON_STR_KEYS) {
            DictOption::Generic
        } else if opt_enabled!(state.opts(), NON_STR_KEYS) {
            DictOption::NonStr
        } else {
            DictOption::Sorted
        }
    }
}

// Before running Python, propagate NeedsSnapshot up the borrowed traversal.
// Save the current value followed by unread siblings, innermost first.
enum Pending {
    Value(OwnedPyRef),
    Array(Vec<OwnedPyRef>),
    Map {
        items: Vec<(OwnedPyRef, OwnedPyRef)>,
        dataclass: bool,
    },
}

#[repr(align(128))]
pub(crate) struct ContainerSerializer<F> {
    writer: BytesWriter,
    formatter: F,
    recursion: u32,
    default_calls: u32,
    state: SerializerState,
    dict_opt: DictOption,
    pending: Vec<Pending>,
    // Reuse only empty buffers. Pending frames own their items until close,
    // including across any nested callbacks.
    spare_array: Vec<OwnedPyRef>,
    spare_map: Vec<(OwnedPyRef, OwnedPyRef)>,
    default: Option<NonNull<PyObject>>,
}

impl<F> ContainerSerializer<F>
where
    F: WriteFormatter,
{
    pub fn new(
        formatter: F,
        state: SerializerState,
        default: Option<NonNull<PyObject>>,
    ) -> Result<ContainerSerializer<F>, SerializeError> {
        Ok(ContainerSerializer::<F> {
            formatter: formatter,
            writer: BytesWriter::new()?,
            state: state,
            dict_opt: DictOption::from_state(state),
            pending: Vec::new(),
            spare_array: Vec::new(),
            spare_map: Vec::new(),
            recursion: 0,
            default_calls: 0,
            default: default,
        })
    }
}

impl<F> ContainerSerializer<F>
where
    F: WriteFormatter + Clone,
{
    pub fn write(&mut self, ptr: *mut PyObject) -> Result<NonNull<PyObject>, SerializeError> {
        let result = self.serialize(ptr).and_then(|()| {
            self.writer
                .finish(opt_enabled!(self.state.opts(), APPEND_NEWLINE))
        });
        match result {
            Ok(bytes) => Ok(bytes),
            Err(err) => {
                cold_path!();
                self.writer.abort();
                Err(err)
            }
        }
    }

    // The borrowed iterators have all returned. Each container still counts
    // towards the recursion limit until its closing delimiter is written.
    // Nested callbacks need their own pending work. Reuse this allocation
    // for the next sibling once all nested walks have finished.
    #[inline(never)]
    fn resume(&mut self) -> Result<(), SerializeError> {
        let mut work = core::mem::take(&mut self.pending);
        for pending in work.drain(..) {
            match pending {
                Pending::Value(value) => self.serialize(value.as_ptr())?,
                Pending::Array(mut items) => {
                    for item in &items {
                        self.serialize_owned(item.as_ptr(), F::item_separator)?;
                    }
                    F::array_close(&mut self.writer)?;
                    self.recursion -= 1;
                    items.clear();
                    self.spare_array = items;
                }
                Pending::Map {
                    mut items,
                    dataclass,
                } => {
                    for (key, value) in &items {
                        let name = PyStrRef::from_ptr(key.as_ptr())
                            .map_err(|_| SerializeError::KeyMustBeStr)?
                            .as_str()
                            .ok_or(SerializeError::InvalidStr)?;
                        if dataclass && name.starts_with('_') {
                            continue;
                        }
                        F::item_separator(&mut self.writer)?;
                        self.serialize_pair(name, value.as_ptr())?;
                    }
                    F::map_close(&mut self.writer)?;
                    self.recursion -= 1;
                    items.clear();
                    self.spare_map = items;
                }
            }
        }
        self.pending = work;
        Ok(())
    }

    #[inline(always)]
    fn serialize_pair(&mut self, key: &str, value: *mut PyObject) -> Result<(), SerializeError> {
        F::write_str(&mut self.writer, key)?;
        self.serialize_owned(value, F::map_key_value_separator)
    }

    #[inline(always)]
    fn serialize_tuple(&mut self, ob: PyTupleRef) -> Result<(), SerializeError> {
        if self.recursion == 254 {
            cold_path!();
            return Err(SerializeError::RecursionLimit);
        }
        if ob.len() == 0 {
            self.writer.reserve_minimum()?;
            self.writer.put_slice(b"[]");
            Ok(())
        } else {
            let mut array_iter = PyTupleIterator::from_tuple(ob).fuse();
            self.serialize_array_inner(&mut array_iter)
        }
    }

    // Free-threaded builds can lose the lock during nested serialization.
    // Sorting retains pointers and converting non-string keys can call Python.
    #[inline]
    fn can_borrow(&self) -> bool {
        !cfg!(Py_GIL_DISABLED) && matches!(self.dict_opt, DictOption::Generic)
    }

    #[inline(always)]
    fn serialize_list(&mut self, mut ob: PyListRef) -> Result<(), SerializeError> {
        if self.recursion == 254 {
            cold_path!();
            return Err(SerializeError::RecursionLimit);
        }
        if ob.len() == 0 {
            self.writer.reserve_minimum()?;
            self.writer.put_slice(b"[]");
            Ok(())
        } else {
            lock_object!(ob.as_ptr());
            let len = ob.len();
            if self.can_borrow() {
                let mut iter = (0..len).map(|i| BorrowedPyRef::from_ptr(ob.get(i)));
                return self.serialize_array_inner(&mut iter);
            }
            let items: Vec<_> = (0..len).map(|i| OwnedPyRef::from_ptr(ob.get(i))).collect();
            let mut iter = items
                .iter()
                .map(|item| BorrowedPyRef::from_ptr(item.as_ptr()));
            self.serialize_array_inner(&mut iter)
        }
    }

    #[inline(never)]
    fn serialize_array_inner<T: Iterator<Item = BorrowedPyRef> + ExactSizeIterator>(
        &mut self,
        array_iter: &mut T,
    ) -> Result<(), SerializeError> {
        if array_iter.len() == 0 {
            self.writer.reserve_minimum()?;
            self.writer.put_slice(b"[]");
            return Ok(());
        }
        self.recursion += 1;
        F::reserve_array(&mut self.writer, array_iter.len(), PER_ITEM_RESERVE)?;

        let result = (|| {
            self.serialize_inline::<true>(array_iter.next().unwrap().as_ptr(), F::array_open)?;
            for each in array_iter.by_ref() {
                self.serialize_inline::<true>(each.as_ptr(), F::item_separator)?;
            }
            Ok(())
        })();
        if let Err(err) = result {
            cold_path!();
            if matches!(err, SerializeError::NeedsSnapshot) {
                self.defer_array(array_iter);
            }
            return Err(err);
        }

        F::array_close(&mut self.writer)?;
        self.recursion -= 1;
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn defer_array(&mut self, array_iter: impl ExactSizeIterator<Item = BorrowedPyRef>) {
        let mut items = core::mem::take(&mut self.spare_array);
        items.extend(array_iter.map(|item| OwnedPyRef::from_ptr(item.as_ptr())));
        self.pending.push(Pending::Array(items));
    }

    #[inline(always)]
    fn serialize_map(&mut self, dict: PyDictRef) -> Result<(), SerializeError> {
        if self.recursion == 254 {
            cold_path!();
            return Err(SerializeError::RecursionLimit);
        }
        if dict.len() == 0 {
            self.writer.reserve_minimum()?;
            self.writer.put_slice(b"{}");
            Ok(())
        } else {
            lock_object!(dict.as_ptr());
            self.recursion += 1;
            match self.dict_opt {
                DictOption::Generic => self.serialize_dict_items::<false>(dict)?,
                DictOption::NonStr => self.serialize_dict_nonstr(dict)?,
                DictOption::Sorted => self.serialize_dict_sorted(dict)?,
            }
            self.recursion -= 1;
            Ok(())
        }
    }

    #[inline]
    fn serialize_dict_items<const DATACLASS: bool>(
        &mut self,
        dict: PyDictRef,
    ) -> Result<(), SerializeError> {
        let iter = PyDictIterator::from_dict(dict);
        if self.can_borrow() {
            self.serialize_dict_generic::<DATACLASS>(iter)
        } else {
            let items = own_pairs(iter);
            self.serialize_dict_generic::<DATACLASS>(items.iter().map(|(key, value)| {
                (
                    BorrowedPyRef::from_ptr(key.as_ptr()),
                    BorrowedPyRef::from_ptr(value.as_ptr()),
                )
            }))
        }
    }

    #[inline(never)]
    fn serialize_dict_generic<const DATACLASS: bool>(
        &mut self,
        mut items: impl ExactSizeIterator<Item = (BorrowedPyRef, BorrowedPyRef)>,
    ) -> Result<(), SerializeError> {
        // Skip the bulk estimate when the keys and values already fit
        // within one minimum reservation at the estimated width.
        if items.len() > MINIMUM_RESERVE / (2 * PER_ITEM_RESERVE) {
            F::reserve_map(&mut self.writer, items.len(), PER_ITEM_RESERVE)?;
        }
        F::map_open(&mut self.writer)?;
        let mut repeating = false;
        while let Some((key, value)) = items.next() {
            let result = if DATACLASS {
                let name = PyStrRef::from_ptr(key.as_ptr())
                    .map_err(|_| SerializeError::KeyMustBeStr)?
                    .as_str()
                    .ok_or(SerializeError::InvalidStr)?;
                if name.starts_with('_') {
                    continue;
                }
                if repeating {
                    F::item_separator(&mut self.writer)?;
                }
                F::write_str(&mut self.writer, name)?;
                self.serialize_inline::<true>(value.as_ptr(), F::map_key_value_separator)
            } else {
                if repeating {
                    F::item_separator(&mut self.writer)?;
                }
                self.serialize_entry(key.as_ptr(), value.as_ptr())
            };
            repeating = true;
            if let Err(err) = result {
                cold_path!();
                if matches!(err, SerializeError::NeedsSnapshot) {
                    let mut pairs = core::mem::take(&mut self.spare_map);
                    pairs.reserve(items.len());
                    extend_pairs(&mut pairs, items);
                    self.pending.push(Pending::Map {
                        items: pairs,
                        dataclass: DATACLASS,
                    });
                }
                return Err(err);
            }
        }

        F::map_close(&mut self.writer)?;
        Ok(())
    }

    #[inline(never)]
    fn serialize_entry(
        &mut self,
        key: *mut PyObject,
        value: *mut PyObject,
    ) -> Result<(), SerializeError> {
        self.serialize_str(PyStrRef::from_ptr(key).map_err(|_| SerializeError::KeyMustBeStr)?)?;
        self.serialize_borrowed_map_value(value)
    }

    #[inline(never)]
    fn serialize_str_value_items(
        &mut self,
        items: &Vec<(&str, *mut PyObject)>,
    ) -> Result<(), SerializeError> {
        F::reserve_map(&mut self.writer, items.len(), PER_ITEM_RESERVE)?;
        F::map_open(&mut self.writer)?;
        let mut repeating = false;
        for (key, val) in items.iter().fuse() {
            if repeating {
                F::item_separator(&mut self.writer)?;
            } else {
                repeating = true;
            }
            self.serialize_pair(key, *val)?;
        }

        F::map_close(&mut self.writer)?;
        Ok(())
    }

    #[inline(never)]
    fn serialize_dict_nonstr(&mut self, dict: PyDictRef) -> Result<(), SerializeError> {
        let opts = self.state.opts() & NOT_PASSTHROUGH;

        // Snapshot the items before converting keys: converting a key can run Python
        // code that mutates or clears this dict.
        let pairs = snapshot_dict_items(dict);
        let mut items: Vec<(String, *mut PyObject)> = Vec::with_capacity(pairs.len());
        for (key, value) in pairs.iter() {
            if let Ok(ob) = PyStrRef::from_ptr(key.as_ptr()) {
                match ob.as_str() {
                    Some(uni) => {
                        items.push((String::from(uni), value.as_ptr()));
                    }
                    None => {
                        cold_path!();
                        return Err(SerializeError::InvalidStr);
                    }
                }
            } else {
                match pyobject_to_string(key.as_ptr(), opts) {
                    Ok(key_as_str) => items.push((key_as_str, value.as_ptr())),
                    Err(err) => {
                        return Err(err);
                    }
                }
            }
        }

        let mut items_as_str: Vec<(&str, *mut PyObject)> = Vec::with_capacity(items.len());
        items
            .iter()
            .fuse()
            .for_each(|(key, val)| items_as_str.push(((*key).as_str(), *val)));

        if opt_enabled!(opts, SORT_KEYS) {
            sort_dict_items(&mut items_as_str);
        }

        self.serialize_str_value_items(&items_as_str)?;
        Ok(())
    }

    #[inline(never)]
    fn serialize_dict_sorted(&mut self, dict: PyDictRef) -> Result<(), SerializeError> {
        // Snapshot the items first: the keys and values are used after iteration, and
        // serializing a value can run Python code that mutates or clears this dict.
        let pairs = snapshot_dict_items(dict);
        let mut items: Vec<(&str, *mut PyObject)> = Vec::with_capacity(pairs.len());
        for (key, value) in pairs.iter() {
            // key
            match PyStrRef::from_ptr(key.as_ptr())
                .map_err(|_| {
                    cold_path!();
                    SerializeError::KeyMustBeStr
                })?
                .as_str()
            {
                None => {
                    cold_path!();
                    return Err(SerializeError::InvalidStr);
                }
                Some(uni) => {
                    items.push((uni, value.as_ptr()));
                }
            }
        }

        sort_dict_items(&mut items);

        self.serialize_str_value_items(&items)?;
        Ok(())
    }

    #[inline(never)]
    fn serialize_dataclass(&mut self, ptr: *mut PyObject) -> Result<(), SerializeError> {
        self.recursion += 1;
        if self.recursion == 255 {
            cold_path!();
            return Err(SerializeError::RecursionLimit);
        }
        self.writer.reserve_minimum()?;
        let dict = OwnedPyRef::from_owned_ptr(unsafe { PyObject_GetAttr(ptr, DICT_STR) });
        if let Some(dict) = dict {
            let ob_type = unsafe { PyObject_Type(ptr) };
            if unsafe { pyo3_ffi::PyDict_Check(dict.as_ptr()) } == 0
                || pydict_contains!(ob_type, SLOTS_STR)
            {
                self.serialize_dataclass_inner_fallback(ptr)?;
            } else {
                self.serialize_dataclass_inner_fast(unsafe {
                    PyDictRef::from_ptr_unchecked(dict.as_ptr())
                })?;
            }
        } else {
            cold_path!();
            unsafe {
                PyErr_Clear();
            }
            self.serialize_dataclass_inner_fallback(ptr)?;
        }
        self.recursion -= 1;
        Ok(())
    }

    #[inline(never)]
    fn serialize_dataclass_inner_fast(&mut self, dict: PyDictRef) -> Result<(), SerializeError> {
        if dict.len() == 0 {
            cold_path!();
            self.writer.put_slice(b"{}");
            return Ok(());
        }

        lock_object!(dict.as_ptr());
        self.serialize_dict_items::<true>(dict)
    }

    #[cold]
    #[inline(never)]
    fn serialize_dataclass_inner_fallback(
        &mut self,
        ptr: *mut PyObject,
    ) -> Result<(), SerializeError> {
        let raw = unsafe { PyObject_GetAttr(ptr, DATACLASS_FIELDS_STR) };
        let Some(fields) = OwnedPyRef::from_owned_ptr(raw) else {
            return Err(SerializeError::UnsupportedType(PyStrRef::from_str(
                "dataclass fields getter failed",
            )));
        };
        if unsafe { pyo3_ffi::PyDict_Check(fields.as_ptr()) } == 0 {
            return Err(SerializeError::UnsupportedType(PyStrRef::from_str(
                "invalid dataclass fields",
            )));
        }
        lock_object!(fields.as_ptr());
        let items = snapshot_dict_items(unsafe { PyDictRef::from_ptr_unchecked(fields.as_ptr()) });
        if items.is_empty() {
            cold_path!();
            self.writer.put_slice(b"{}");
            return Ok(());
        }
        F::reserve_map(&mut self.writer, items.len(), PER_ITEM_RESERVE)?;
        F::map_open(&mut self.writer)?;

        let mut repeating = false;
        for (attr, field) in items {
            let Some(field_type) = OwnedPyRef::from_owned_ptr(unsafe {
                PyObject_GetAttr(field.as_ptr(), FIELD_TYPE_STR)
            }) else {
                return Err(SerializeError::UnsupportedType(PyStrRef::from_str(
                    "dataclass field type getter failed",
                )));
            };
            if unsafe {
                !core::ptr::eq(
                    field_type.as_ptr().cast::<crate::ffi::PyTypeObject>(),
                    FIELD_TYPE,
                )
            } {
                continue;
            }

            let key_as_str = if let Ok(key) = PyStrRef::from_ptr(attr.as_ptr()) {
                key.as_str()
            } else if unsafe { pyo3_ffi::PyUnicode_Check(attr.as_ptr()) } != 0 {
                unsafe { PyStrSubclassRef::from_ptr_unchecked(attr.as_ptr()) }.as_str()
            } else {
                return Err(SerializeError::KeyMustBeStr);
            }
            .ok_or(SerializeError::InvalidStr)?;
            if key_as_str.starts_with('_') {
                continue;
            }

            if repeating {
                F::item_separator(&mut self.writer)?;
            } else {
                repeating = true;
            }
            let value = unsafe { PyObject_GetAttr(ptr, attr.as_ptr()) };
            if value.is_null() {
                return Err(SerializeError::UnsupportedType(PyStrRef::from_str(
                    "dataclass field getter failed",
                )));
            }
            debug_assert!(unsafe { Py_REFCNT(value) >= 1 });
            let result = self.serialize_pair(key_as_str, value);
            unsafe { Py_DECREF(value) };
            result?;
        }

        F::map_close(&mut self.writer)?;
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn serialize_unknown(&mut self, ptr: *mut PyObject) -> Result<(), SerializeError> {
        match self.default {
            Some(callable) => {
                if self.default_calls == 255 {
                    cold_path!();
                    return Err(SerializeError::DefaultRecursionLimit);
                }
                self.default_calls += 1;
                #[allow(clippy::cast_sign_loss)]
                let nargs = unsafe { PyVectorcall_NARGS(1) as usize };
                let default_obj = unsafe {
                    PyObject_Vectorcall(
                        callable.as_ptr(),
                        &raw const ptr,
                        nargs,
                        core::ptr::null_mut(),
                    )
                };
                if default_obj.is_null() {
                    cold_path!();
                    Err(SerializeError::UnsupportedType(
                        format_default_unserializable(ptr),
                    ))
                } else {
                    let res = self.serialize(default_obj);
                    unsafe {
                        Py_DECREF(default_obj);
                    }
                    self.default_calls -= 1;
                    res
                }
            }
            None => Err(SerializeError::UnsupportedType(
                format_default_unserializable(ptr),
            )),
        }
    }

    #[cold]
    #[inline(never)]
    fn serialize_numpy_array(&mut self, ptr: *mut PyObject) -> Result<(), SerializeError> {
        match NumpyArray::new(self.formatter.clone(), ptr, self.state.opts()) {
            Ok(serializer) => serializer.write(&mut self.writer),
            Err(PyArrayError::Malformed) => Err(SerializeError::NumpyMalformed),
            Err(PyArrayError::NotContiguous | PyArrayError::UnsupportedDataType)
                if self.default.is_some() =>
            {
                self.serialize_unknown(ptr)
            }
            Err(PyArrayError::NotContiguous) => Err(SerializeError::NumpyNotCContiguous),
            Err(PyArrayError::NotNativeEndian) => Err(SerializeError::NumpyNotNativeEndian),
            Err(PyArrayError::UnsupportedDataType) => Err(SerializeError::NumpyUnsupportedDatatype),
        }
    }

    #[cold]
    #[inline(never)]
    fn serialize_numpy_scalar(&mut self, ptr: *mut PyObject) -> Result<(), SerializeError> {
        NumpyScalar::new(ptr, self.state.opts()).write(&mut self.writer)
    }

    #[inline(always)]
    fn serialize_str(&mut self, ob: PyStrRef) -> Result<(), SerializeError> {
        // Building a str's UTF-8 form can block, which lets other threads change the
        // container holding it.
        #[cfg(Py_GIL_DISABLED)]
        let _owner = (!ob.has_cached_utf8()).then(|| OwnedPyRef::from_ptr(ob.as_ptr()));
        {
            match ob.as_str() {
                Some(uni) => {
                    F::write_str(&mut self.writer, uni)?;
                    Ok(())
                }
                None => {
                    cold_path!();
                    Err(SerializeError::InvalidStr)
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn serialize_str_subclass(&mut self, ob: PyStrSubclassRef) -> Result<(), SerializeError> {
        {
            match ob.as_str() {
                Some(uni) => {
                    F::write_str(&mut self.writer, uni)?;
                    Ok(())
                }
                None => {
                    cold_path!();
                    Err(SerializeError::InvalidStr)
                }
            }
        }
    }

    #[inline(always)]
    fn serialize_none(&mut self) {
        self.writer.put_null();
    }

    #[inline(always)]
    fn serialize_bool(&mut self, ob: PyBoolRef) {
        self.writer
            .put_bool(unsafe { core::ptr::eq(ob.as_ptr(), TRUE) })
    }

    #[cold]
    #[inline(never)]
    fn serialize_uuid(&mut self, ob: PyUuidRef) -> Result<(), SerializeError> {
        self.writer.quote();
        write_uuid(ob, &mut self.writer)?;
        self.writer.quote();
        Ok(())
    }

    #[inline(never)]
    fn serialize_datetime(&mut self, ob: PyDateTimeRef) -> Result<(), SerializeError> {
        // tzinfo methods can run Python code, which can mutate the container holding
        // the datetime and drop its last reference.
        let _owner = OwnedPyRef::from_ptr(ob.as_ptr());
        if self.state.is_enabled(PASSTHROUGH_DATETIME) {
            cold_path!();
            self.serialize_unknown(ob.as_ptr())
        } else {
            self.writer.quote();
            write_datetime(ob, self.state.opts(), &mut self.writer).map_err(|_| {
                cold_path!();
                SerializeError::DatetimeLibraryUnsupported
            })?;
            self.writer.quote();
            Ok(())
        }
    }

    #[cold]
    #[inline(never)]
    fn serialize_date(&mut self, ob: PyDateRef) -> Result<(), SerializeError> {
        if self.state.is_enabled(PASSTHROUGH_DATETIME) {
            cold_path!();
            self.serialize_unknown(ob.as_ptr())
        } else {
            self.writer.quote();
            write_date(ob, &mut self.writer);
            self.writer.quote();
            Ok(())
        }
    }

    #[cold]
    #[inline(never)]
    fn serialize_time(&mut self, ob: PyTimeRef) -> Result<(), SerializeError> {
        if self.state.is_enabled(PASSTHROUGH_DATETIME) {
            cold_path!();
            self.serialize_unknown(ob.as_ptr())
        } else {
            self.writer.quote();
            write_time(ob, self.state.opts(), &mut self.writer)?;
            self.writer.quote();
            Ok(())
        }
    }

    #[cold]
    #[inline(never)]
    fn serialize_enum(&mut self, ptr: *mut PyObject) -> Result<(), SerializeError> {
        let value = unsafe { PyObject_GetAttr(ptr, VALUE_STR) };
        if value.is_null() {
            return Err(SerializeError::UnsupportedType(PyStrRef::from_str(
                "enum value getter failed",
            )));
        }
        debug_assert!(unsafe { Py_REFCNT(value) >= 1 });
        let result = self.serialize(value);
        unsafe { Py_DECREF(value) };
        result
    }

    // Inlining value dispatch helps numeric arrays but slows small dictionaries.
    #[inline(never)]
    fn serialize_borrowed_map_value(&mut self, ptr: *mut PyObject) -> Result<(), SerializeError> {
        self.serialize_inline::<true>(ptr, F::map_key_value_separator)
    }

    // Only callers with no borrowed parent can run the pending callbacks.
    #[inline(never)]
    fn serialize(&mut self, ptr: *mut PyObject) -> Result<(), SerializeError> {
        self.serialize_owned(ptr, BytesWriter::reserve_minimum)
    }

    #[inline(always)]
    fn serialize_owned(
        &mut self,
        ptr: *mut PyObject,
        prefix: fn(&mut BytesWriter) -> Result<(), SerializeError>,
    ) -> Result<(), SerializeError> {
        match self.serialize_inline::<false>(ptr, prefix) {
            Err(SerializeError::NeedsSnapshot) => self.resume(),
            result => result,
        }
    }

    #[inline(always)]
    fn serialize_inline<const BORROW: bool>(
        &mut self,
        ptr: *mut PyObject,
        prefix: fn(&mut BytesWriter) -> Result<(), SerializeError>,
    ) -> Result<(), SerializeError> {
        // Write the delimiter and reserve space for the value in one check.
        // Standalone values pass reserve_minimum as their prefix.
        prefix(&mut self.writer)?;
        debug_assert!(self.writer.remaining_mut() >= MINIMUM_RESERVE);
        match pyobject_to_obtype_likely(PyTypeRef::from_pyobject(ptr)) {
            Some(ObType::Str) => {
                self.serialize_str(unsafe { PyStrRef::from_ptr_unchecked(ptr) })?
            }
            Some(ObType::Int) => {
                serialize_int(
                    &mut self.writer,
                    unsafe { PyIntRef::from_ptr_unchecked(ptr) },
                    self.state.is_enabled(STRICT_INTEGER),
                )?;
            }
            Some(ObType::Bool) => {
                self.serialize_bool(unsafe { PyBoolRef::from_ptr_unchecked(ptr) })
            }
            Some(ObType::None) => {
                self.serialize_none();
            }
            Some(ObType::Float) => {
                serialize_float(&mut self.writer, unsafe {
                    PyFloatRef::from_ptr_unchecked(ptr)
                });
            }
            Some(ObType::List) => {
                self.serialize_list(unsafe { PyListRef::from_ptr_unchecked(ptr) })?
            }
            Some(ObType::Dict) => {
                self.serialize_map(unsafe { PyDictRef::from_ptr_unchecked(ptr) })?
            }
            // Datetimes can call tzinfo. Even classification of other types can
            // call Python, so stop before inspecting an unknown type.
            Some(ObType::Datetime) | None if BORROW && self.can_borrow() => {
                cold_path!();
                self.pending.push(Pending::Value(OwnedPyRef::from_ptr(ptr)));
                return Err(SerializeError::NeedsSnapshot);
            }
            Some(ObType::Datetime) => {
                self.serialize_datetime(unsafe { PyDateTimeRef::from_ptr_unchecked(ptr) })?;
            }
            Some(_) => unreachable_unchecked!(),
            None => {
                cold_path!();
                self.serialize_unlikely(ptr)?
            }
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn serialize_unlikely(&mut self, ptr: *mut PyObject) -> Result<(), SerializeError> {
        // These types can run Python code (type classification, default, attribute
        // access) or contain other objects, either of which can mutate the container
        // holding this one and drop its last reference.
        let _owner = OwnedPyRef::from_ptr(ptr);
        match pyobject_to_obtype_unlikely(PyTypeRef::from_pyobject(ptr), self.state.opts()) {
            ObType::List => self.serialize_list(unsafe { PyListRef::from_ptr_unchecked(ptr) })?,
            ObType::Dict => self.serialize_map(unsafe { PyDictRef::from_ptr_unchecked(ptr) })?,
            ObType::Int => serialize_int(
                &mut self.writer,
                unsafe { PyIntRef::from_ptr_unchecked(ptr) },
                self.state.is_enabled(STRICT_INTEGER),
            )?,
            ObType::Datetime => {
                self.serialize_datetime(unsafe { PyDateTimeRef::from_ptr_unchecked(ptr) })?;
            }
            ObType::Uuid => self.serialize_uuid(unsafe { PyUuidRef::from_ptr_unchecked(ptr) })?,
            ObType::Date => self.serialize_date(unsafe { PyDateRef::from_ptr_unchecked(ptr) })?,
            ObType::Time => self.serialize_time(unsafe { PyTimeRef::from_ptr_unchecked(ptr) })?,
            ObType::StrSubclass => {
                cold_path!();
                self.serialize_str_subclass(unsafe { PyStrSubclassRef::from_ptr_unchecked(ptr) })?;
            }
            ObType::Float => {
                serialize_float(&mut self.writer, unsafe {
                    PyFloatRef::from_ptr_unchecked(ptr)
                });
            }
            ObType::Fragment => {
                cold_path!();
                serialize_fragment(&mut self.writer, unsafe {
                    PyFragmentRef::from_ptr_unchecked(ptr)
                })?;
            }
            ObType::Unknown => {
                cold_path!();
                self.serialize_unknown(ptr)?;
            }
            ObType::Tuple => {
                self.serialize_tuple(unsafe { PyTupleRef::from_ptr_unchecked(ptr) })?
            }
            ObType::Dataclass => self.serialize_dataclass(ptr)?,
            ObType::NumpyScalar => {
                cold_path!();
                self.serialize_numpy_scalar(ptr)?;
            }
            ObType::NumpyArray => {
                cold_path!();
                self.serialize_numpy_array(ptr)?;
            }
            ObType::Enum => self.serialize_enum(ptr)?,
            ObType::None | ObType::Bool | ObType::Str => unreachable_unchecked!(),
        }
        Ok(())
    }
}

#[inline(never)]
fn sort_dict_items(items: &mut Vec<(&str, *mut PyObject)>) {
    items.sort_unstable_by(|a, b| a.0.cmp(b.0));
}

/// Snapshot a dict's key/value pairs into owned references. The caller must keep the
/// dict locked (free-threaded builds) and alive. Serializing a key or value can run
/// Python code that mutates or clears the dict, so the walk uses this snapshot.
#[inline(never)]
fn snapshot_dict_items(dict: PyDictRef) -> Vec<(OwnedPyRef, OwnedPyRef)> {
    own_pairs(PyDictIterator::from_dict(dict))
}

#[inline(never)]
fn own_pairs(
    items: impl Iterator<Item = (BorrowedPyRef, BorrowedPyRef)>,
) -> Vec<(OwnedPyRef, OwnedPyRef)> {
    let mut pairs = Vec::with_capacity(items.size_hint().0);
    extend_pairs(&mut pairs, items);
    pairs
}

#[inline(always)]
fn extend_pairs(
    pairs: &mut Vec<(OwnedPyRef, OwnedPyRef)>,
    items: impl Iterator<Item = (BorrowedPyRef, BorrowedPyRef)>,
) {
    for (key, value) in items {
        pairs.push((
            OwnedPyRef::from_ptr(key.as_ptr()),
            OwnedPyRef::from_ptr(value.as_ptr()),
        ));
    }
}
