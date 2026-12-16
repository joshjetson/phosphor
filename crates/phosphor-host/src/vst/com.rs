//! The objects Phosphor hands a VST3 plugin: the host itself, and its word
//! on which of the plugin's interfaces it calls; the handler its controller
//! reports edits to; the messages its two halves send each other; and a
//! stream over a byte buffer for its state.
//!
//! All main-thread objects: nothing here is touched while processing.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_void, CStr, CString};

use vst3::Steinberg::Vst::{
    IAttributeList, IAttributeListTrait, IAudioProcessor, IComponent, IComponentHandler, IComponentHandlerTrait,
    IConnectionPoint, IEditController, IHostApplication, IHostApplicationTrait, IMessage, IMessageTrait, IMidiMapping,
    IPlugInterfaceSupport, IPlugInterfaceSupportTrait, ParamID, String128, TChar,
};
use vst3::Steinberg::{
    kInvalidArgument, kNoInterface, kResultFalse, kResultOk, kResultTrue, FIDString, IBStream, IBStreamTrait, TUID,
};
use vst3::{Class, ComWrapper, Interface};

/// Phosphor, as a plugin sees it.
pub(crate) struct HostApplication;

impl Class for HostApplication {
    type Interfaces = (IHostApplication, IPlugInterfaceSupport);
}

/// The plugin-side interfaces Phosphor calls, which a plugin may ask about
/// before deciding what to offer.
const USED: [[u8; 16]; 5] =
    [IComponent::IID, IAudioProcessor::IID, IEditController::IID, IConnectionPoint::IID, IMidiMapping::IID];

impl IPlugInterfaceSupportTrait for HostApplication {
    unsafe fn isPlugInterfaceSupported(&self, iid: *const TUID) -> vst3::Steinberg::tresult {
        if iid.is_null() {
            return kInvalidArgument;
        }
        let iid = unsafe { *iid }.map(|c| c as u8);
        if USED.contains(&iid) { kResultTrue } else { kResultFalse }
    }
}

impl IHostApplicationTrait for HostApplication {
    unsafe fn getName(&self, name: *mut String128) -> vst3::Steinberg::tresult {
        if name.is_null() {
            return kInvalidArgument;
        }
        write_wide("Phosphor", unsafe { &mut *name });
        kResultOk
    }

    /// The two objects a plugin may ask its host to make: a message for its
    /// halves to talk through, and the list of values a message carries.
    unsafe fn createInstance(&self, cid: *mut TUID, _iid: *mut TUID, obj: *mut *mut c_void) -> vst3::Steinberg::tresult {
        if cid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        let cid = unsafe { *cid }.map(|c| c as u8);
        let made = if cid == IMessage::IID {
            ComWrapper::new(Message::default()).to_com_ptr::<IMessage>().map(|p| p.into_raw().cast::<c_void>())
        } else if cid == IAttributeList::IID {
            ComWrapper::new(AttributeList::default()).to_com_ptr::<IAttributeList>().map(|p| p.into_raw().cast::<c_void>())
        } else {
            None
        };
        match made {
            Some(ptr) => {
                unsafe { *obj = ptr };
                kResultOk
            }
            None => {
                unsafe { *obj = std::ptr::null_mut() };
                kNoInterface
            }
        }
    }
}

/// Where a controller says a control moved under its own hand, or that it
/// needs the host to look again. Without a plugin window nothing moves a
/// control but Phosphor, so there is nothing to hear yet; a controller
/// still needs someone to tell.
pub(crate) struct ComponentHandler;

impl Class for ComponentHandler {
    type Interfaces = (IComponentHandler,);
}

impl IComponentHandlerTrait for ComponentHandler {
    unsafe fn beginEdit(&self, _id: ParamID) -> vst3::Steinberg::tresult {
        kResultOk
    }

    unsafe fn performEdit(&self, _id: ParamID, _value: f64) -> vst3::Steinberg::tresult {
        kResultOk
    }

    unsafe fn endEdit(&self, _id: ParamID) -> vst3::Steinberg::tresult {
        kResultOk
    }

    unsafe fn restartComponent(&self, _flags: i32) -> vst3::Steinberg::tresult {
        kResultOk
    }
}

/// A message between a plugin's component and its controller.
#[derive(Default)]
pub(crate) struct Message {
    id: RefCell<Option<CString>>,
    attributes: RefCell<Option<ComWrapper<AttributeList>>>,
}

impl Class for Message {
    type Interfaces = (IMessage,);
}

impl IMessageTrait for Message {
    unsafe fn getMessageID(&self) -> FIDString {
        self.id.borrow().as_ref().map_or(std::ptr::null(), |id| id.as_ptr())
    }

    unsafe fn setMessageID(&self, id: FIDString) {
        *self.id.borrow_mut() = (!id.is_null()).then(|| unsafe { CStr::from_ptr(id) }.to_owned());
    }

    unsafe fn getAttributes(&self) -> *mut IAttributeList {
        let mut attributes = self.attributes.borrow_mut();
        let list = attributes.get_or_insert_with(|| ComWrapper::new(AttributeList::default()));
        // Not a new reference: the standard's own host hands back the one it
        // keeps, and the plugin does not release it.
        list.as_com_ref::<IAttributeList>().map_or(std::ptr::null_mut(), |r| r.as_ptr())
    }
}

enum Attribute {
    Int(i64),
    Float(f64),
    String(Vec<TChar>),
    Binary(Vec<u8>),
}

/// The values a message carries, by name.
#[derive(Default)]
pub(crate) struct AttributeList {
    values: RefCell<HashMap<Vec<u8>, Attribute>>,
}

impl Class for AttributeList {
    type Interfaces = (IAttributeList,);
}

fn key(id: *const std::ffi::c_char) -> Option<Vec<u8>> {
    (!id.is_null()).then(|| unsafe { CStr::from_ptr(id) }.to_bytes().to_vec())
}

impl IAttributeListTrait for AttributeList {
    unsafe fn setInt(&self, id: *const std::ffi::c_char, value: i64) -> vst3::Steinberg::tresult {
        let Some(key) = key(id) else { return kInvalidArgument };
        self.values.borrow_mut().insert(key, Attribute::Int(value));
        kResultOk
    }

    unsafe fn getInt(&self, id: *const std::ffi::c_char, value: *mut i64) -> vst3::Steinberg::tresult {
        match key(id).and_then(|k| match self.values.borrow().get(&k) {
            Some(Attribute::Int(v)) => Some(*v),
            _ => None,
        }) {
            Some(v) if !value.is_null() => {
                unsafe { *value = v };
                kResultOk
            }
            _ => kResultFalse,
        }
    }

    unsafe fn setFloat(&self, id: *const std::ffi::c_char, value: f64) -> vst3::Steinberg::tresult {
        let Some(key) = key(id) else { return kInvalidArgument };
        self.values.borrow_mut().insert(key, Attribute::Float(value));
        kResultOk
    }

    unsafe fn getFloat(&self, id: *const std::ffi::c_char, value: *mut f64) -> vst3::Steinberg::tresult {
        match key(id).and_then(|k| match self.values.borrow().get(&k) {
            Some(Attribute::Float(v)) => Some(*v),
            _ => None,
        }) {
            Some(v) if !value.is_null() => {
                unsafe { *value = v };
                kResultOk
            }
            _ => kResultFalse,
        }
    }

    unsafe fn setString(&self, id: *const std::ffi::c_char, string: *const TChar) -> vst3::Steinberg::tresult {
        let Some(key) = key(id) else { return kInvalidArgument };
        if string.is_null() {
            return kInvalidArgument;
        }
        let mut text = Vec::new();
        let mut at = 0;
        // SAFETY: a NUL-terminated wide string, as the standard requires.
        while unsafe { *string.add(at) } != 0 {
            text.push(unsafe { *string.add(at) });
            at += 1;
        }
        self.values.borrow_mut().insert(key, Attribute::String(text));
        kResultOk
    }

    unsafe fn getString(&self, id: *const std::ffi::c_char, string: *mut TChar, size: u32) -> vst3::Steinberg::tresult {
        let values = self.values.borrow();
        let Some(Attribute::String(text)) = key(id).and_then(|k| values.get(&k)) else { return kResultFalse };
        let room = size as usize / std::mem::size_of::<TChar>();
        if string.is_null() || room == 0 {
            return kInvalidArgument;
        }
        let n = text.len().min(room - 1);
        for (i, &c) in text[..n].iter().enumerate() {
            unsafe { *string.add(i) = c };
        }
        unsafe { *string.add(n) = 0 };
        kResultOk
    }

    unsafe fn setBinary(&self, id: *const std::ffi::c_char, data: *const c_void, size: u32) -> vst3::Steinberg::tresult {
        let Some(key) = key(id) else { return kInvalidArgument };
        let bytes = if data.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(data.cast::<u8>(), size as usize) }.to_vec() };
        self.values.borrow_mut().insert(key, Attribute::Binary(bytes));
        kResultOk
    }

    unsafe fn getBinary(&self, id: *const std::ffi::c_char, data: *mut *const c_void, size: *mut u32) -> vst3::Steinberg::tresult {
        let values = self.values.borrow();
        let Some(Attribute::Binary(bytes)) = key(id).and_then(|k| values.get(&k)) else { return kResultFalse };
        if data.is_null() || size.is_null() {
            return kInvalidArgument;
        }
        // The bytes stay where they are, owned by this list, for as long as
        // the message lives — which is what the standard promises the caller.
        unsafe {
            *data = bytes.as_ptr().cast();
            *size = bytes.len() as u32;
        }
        kResultOk
    }
}

/// A stream over bytes in memory: what a plugin saves its state into and
/// reads it back from.
#[derive(Default)]
pub(crate) struct Stream {
    pub bytes: RefCell<Vec<u8>>,
    at: Cell<usize>,
}

impl Stream {
    pub fn reading(bytes: &[u8]) -> Self {
        Self { bytes: RefCell::new(bytes.to_vec()), at: Cell::new(0) }
    }
}

impl Class for Stream {
    type Interfaces = (IBStream,);
}

impl IBStreamTrait for Stream {
    unsafe fn read(&self, buffer: *mut c_void, wanted: i32, read: *mut i32) -> vst3::Steinberg::tresult {
        let bytes = self.bytes.borrow();
        let at = self.at.get().min(bytes.len());
        let n = (wanted.max(0) as usize).min(bytes.len() - at);
        if n > 0 && !buffer.is_null() {
            unsafe { std::ptr::copy_nonoverlapping(bytes[at..].as_ptr(), buffer.cast::<u8>(), n) };
        }
        self.at.set(at + n);
        if !read.is_null() {
            unsafe { *read = n as i32 };
        }
        kResultOk
    }

    unsafe fn write(&self, buffer: *mut c_void, count: i32, written: *mut i32) -> vst3::Steinberg::tresult {
        if buffer.is_null() || count < 0 {
            return kInvalidArgument;
        }
        let data = unsafe { std::slice::from_raw_parts(buffer.cast::<u8>(), count as usize) };
        let mut bytes = self.bytes.borrow_mut();
        let at = self.at.get();
        if bytes.len() < at + data.len() {
            bytes.resize(at + data.len(), 0);
        }
        bytes[at..at + data.len()].copy_from_slice(data);
        self.at.set(at + data.len());
        if !written.is_null() {
            unsafe { *written = count };
        }
        kResultOk
    }

    unsafe fn seek(&self, pos: i64, mode: i32, result: *mut i64) -> vst3::Steinberg::tresult {
        let len = self.bytes.borrow().len() as i64;
        let base = match mode {
            0 => 0,                     // kIBSeekSet
            1 => self.at.get() as i64,  // kIBSeekCur
            2 => len,                   // kIBSeekEnd
            _ => return kInvalidArgument,
        };
        let to = (base + pos).clamp(0, len);
        self.at.set(to as usize);
        if !result.is_null() {
            unsafe { *result = to };
        }
        kResultOk
    }

    unsafe fn tell(&self, pos: *mut i64) -> vst3::Steinberg::tresult {
        if pos.is_null() {
            return kInvalidArgument;
        }
        unsafe { *pos = self.at.get() as i64 };
        kResultOk
    }
}

/// `text` into a fixed wide-string field, NUL-terminated.
pub(crate) fn write_wide(text: &str, field: &mut [TChar]) {
    let mut n = 0;
    for (slot, c) in field.iter_mut().zip(text.encode_utf16()) {
        *slot = c as TChar;
        n += 1;
    }
    let end = n.min(field.len().saturating_sub(1));
    if let Some(slot) = field.get_mut(end) {
        *slot = 0;
    }
}

/// A fixed wide-string field as text.
pub(crate) fn read_wide(field: &[TChar]) -> String {
    let units: Vec<u16> = field.iter().copied().take_while(|&c| c != 0).collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plugin may ask the host which of its own interfaces the host will
    /// call; Phosphor answers for the ones it does, and no others.
    #[test]
    fn the_host_says_which_plugin_interfaces_it_calls() {
        let host = ComWrapper::new(HostApplication);
        let support = host.as_com_ref::<IPlugInterfaceSupport>().expect("the host answers what it supports");
        let ask = |iid: [u8; 16]| -> vst3::Steinberg::tresult {
            let tuid: TUID = iid.map(|b| b as std::ffi::c_char);
            unsafe { support.isPlugInterfaceSupported(&tuid) }
        };
        assert_eq!(ask(IMidiMapping::IID), kResultTrue);
        assert_eq!(ask(IAudioProcessor::IID), kResultTrue);
        assert_eq!(ask(IMessage::IID), kResultFalse, "a host-side interface is not a plugin's");
    }
}
