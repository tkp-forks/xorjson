// SPDX-License-Identifier: MPL-2.0
// Copyright ijl (2026)

#[derive(Clone)]
#[repr(transparent)]
pub(crate) struct BorrowedPyRef {
    ptr: core::ptr::NonNull<pyo3_ffi::PyObject>,
}

unsafe impl Send for BorrowedPyRef {}
unsafe impl Sync for BorrowedPyRef {}

impl PartialEq for BorrowedPyRef {
    fn eq(&self, other: &Self) -> bool {
        self.ptr == other.ptr
    }
}

impl BorrowedPyRef {
    #[inline]
    pub fn from_ptr(ptr: *mut pyo3_ffi::PyObject) -> Self {
        debug_assert!(!ptr.is_null());
        Self::from_borrowed_ptr(ptr)
    }

    #[inline]
    pub fn from_borrowed_ptr(ptr: *mut pyo3_ffi::PyObject) -> Self {
        debug_assert!(!ptr.is_null());
        Self { ptr: nonnull!(ptr) }
    }

    #[inline]
    pub fn as_ptr(&self) -> *mut pyo3_ffi::PyObject {
        self.ptr.as_ptr()
    }
}

/// A strong reference that is released when dropped.
///
/// Serializing an item can run Python code (for example `default`, or a
/// `tzinfo.utcoffset`) that mutates or clears the container the item was read from and
/// drops the last reference to it. Holding one of these keeps the object alive while it
/// is serialized. This is required on free-threaded builds, where another thread can
/// remove the object from a container, and with the GIL, where the same thread's
/// re-entrant callback can.
#[repr(transparent)]
pub(crate) struct OwnedPyRef {
    ptr: core::ptr::NonNull<pyo3_ffi::PyObject>,
}

impl OwnedPyRef {
    /// Take ownership of a new reference, or return None on a null result.
    #[inline]
    pub fn from_owned_ptr(ptr: *mut pyo3_ffi::PyObject) -> Option<Self> {
        core::ptr::NonNull::new(ptr).map(|ptr| Self { ptr })
    }

    #[inline]
    pub fn from_ptr(ptr: *mut pyo3_ffi::PyObject) -> Self {
        debug_assert!(!ptr.is_null());
        unsafe {
            pyo3_ffi::Py_INCREF(ptr);
        }
        Self { ptr: nonnull!(ptr) }
    }

    #[inline]
    pub fn as_ptr(&self) -> *mut pyo3_ffi::PyObject {
        self.ptr.as_ptr()
    }
}

impl Drop for OwnedPyRef {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            pyo3_ffi::Py_DECREF(self.ptr.as_ptr());
        }
    }
}
