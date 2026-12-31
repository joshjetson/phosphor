//! The computer's sound on macOS: ScreenCaptureKit, asked for sound and
//! next to no picture.
//!
//! A stream is made with a filter — one application's sound, or the whole
//! display's — and a configuration that captures audio, leaves Phosphor's
//! own sound out, and asks for a two-pixel picture once a second, since
//! the service will not run without one. The service hands its sound to
//! an object of ours on a queue of ours, a buffer every few tens of
//! milliseconds, and [`Feed`] takes it from there.
//!
//! The framework is loaded when it is first needed rather than linked: a
//! Mac too old to have it still runs Phosphor, and is told plainly that
//! recording its sound needs macOS 13. For the same reason the few
//! CoreMedia and CoreGraphics functions used are looked up by name, and
//! the Objective-C calls are spelled out by hand — every one of them is
//! checked against the system's own description of the method by the
//! tests below, which need no permission and start nothing.
//!
//! The Screen Recording permission is asked for the first time a capture
//! starts. Until the player allows it (System Settings → Privacy &
//! Security → Screen Recording, then reopening the terminal) the start is
//! refused, and said so, rather than recording silence.

use std::ffi::{c_char, c_void, CStr};
use std::panic::AssertUnwindSafe;
use std::sync::{mpsc, Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use block2::RcBlock;
use objc2::encode::{Encode, Encoding};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, AnyProtocol, Bool, ClassBuilder, NSObject, Sel};
use objc2::{msg_send, sel, ClassType};

use super::{computer_ring, AppInfo, Availability, Capture, Feed, MakeConvert, OpenError, Opened, Target};

const SCREEN_CAPTURE_KIT: &CStr = c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit";
const APP_KIT: &CStr = c"/System/Library/Frameworks/AppKit.framework/AppKit";

/// The service's code for a capture the player has not allowed.
const USER_DECLINED: isize = -3801;

/// The rates the service delivers at. Anything else is asked for at 48k
/// and converted.
const SERVICE_RATES: [u32; 4] = [8_000, 16_000, 24_000, 48_000];

/// How long a call into the service may take before it is given up on.
const PATIENCE: Duration = Duration::from_secs(5);

/// `SCStreamOutputTypeAudio`.
const AUDIO_OUTPUT: isize = 1;

/// Not moved past by `dlopen`, so a lookup from the default handle finds
/// any library loaded.
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
const RTLD_LAZY: i32 = 1;

extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    // libdispatch is part of the system library every program links.
    fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut AnyObject;
}

/// A CoreMedia time: `value / timescale` seconds.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct CMTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

// SAFETY: the C struct's layout, field for field; anonymous in C, so `?`.
unsafe impl Encode for CMTime {
    const ENCODING: Encoding = Encoding::Struct("?", &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING]);
}

impl CMTime {
    /// `kCMTimeFlags_Valid`.
    const VALID: u32 = 1;

    fn seconds(self) -> Option<f64> {
        (self.flags & Self::VALID != 0 && self.timescale > 0).then(|| self.value as f64 / f64::from(self.timescale))
    }
}

/// The parts of `AudioStreamBasicDescription` read here.
#[repr(C)]
struct Asbd {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels_per_frame: u32,
    bits_per_channel: u32,
    reserved: u32,
}

/// `kAudioFormatFlagIsFloat`.
const IS_FLOAT: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
struct AudioBuffer {
    channels: u32,
    bytes: u32,
    data: *mut c_void,
}

/// An `AudioBufferList` with room for a stereo capture in two buffers.
#[repr(C)]
struct BufferList {
    count: u32,
    buffers: [AudioBuffer; 2],
}

/// The C functions used, looked up once the framework is loaded.
struct Api {
    preflight: unsafe extern "C" fn() -> bool,
    request: unsafe extern "C" fn() -> bool,
    presentation_time: unsafe extern "C" fn(*mut c_void) -> CMTime,
    host_clock: unsafe extern "C" fn() -> *mut c_void,
    clock_time: unsafe extern "C" fn(*mut c_void) -> CMTime,
    format: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    description: unsafe extern "C" fn(*mut c_void) -> *const Asbd,
    #[allow(clippy::type_complexity)]
    buffer_list: unsafe extern "C" fn(
        *mut c_void,
        *mut usize,
        *mut BufferList,
        usize,
        *const c_void,
        *const c_void,
        u32,
        *mut *mut c_void,
    ) -> i32,
    release: unsafe extern "C" fn(*const c_void),
}

/// A looked-up symbol as the function pointer `F` it is.
///
/// # Safety
/// `F` must be a function pointer type matching the C function `ptr` names.
unsafe fn as_fn<F: Copy>(ptr: *mut c_void) -> F {
    // SAFETY: the caller's; a function pointer is the size of a pointer.
    unsafe { std::mem::transmute_copy::<*mut c_void, F>(&ptr) }
}

/// The framework, loaded, and its functions — `None` on a Mac without it.
fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        // SAFETY: loading a system framework by its fixed path.
        if unsafe { dlopen(SCREEN_CAPTURE_KIT.as_ptr(), RTLD_LAZY) }.is_null() {
            return None;
        }
        macro_rules! look_up {
            ($name:literal) => {{
                // SAFETY: a lookup by name; a missing symbol is null, and
                // a found one is the C function of that name, whose type
                // is the field's.
                let found = unsafe { dlsym(RTLD_DEFAULT, $name.as_ptr()) };
                if found.is_null() {
                    return None;
                }
                unsafe { as_fn(found) }
            }};
        }
        Some(Api {
            preflight: look_up!(c"CGPreflightScreenCaptureAccess"),
            request: look_up!(c"CGRequestScreenCaptureAccess"),
            presentation_time: look_up!(c"CMSampleBufferGetPresentationTimeStamp"),
            host_clock: look_up!(c"CMClockGetHostTimeClock"),
            clock_time: look_up!(c"CMClockGetTime"),
            format: look_up!(c"CMSampleBufferGetFormatDescription"),
            description: look_up!(c"CMAudioFormatDescriptionGetStreamBasicDescription"),
            buffer_list: look_up!(c"CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer"),
            release: look_up!(c"CFRelease"),
        })
    })
    .as_ref()
}

fn class(name: &CStr) -> Option<&'static AnyClass> {
    AnyClass::get(name)
}

/// Why a Mac without the framework, or without its sound capture, can't.
const TOO_OLD: &str = "recording the computer's sound needs macOS 13 or newer";

pub(super) fn availability() -> Availability {
    let too_old = || Availability::Unavailable(TOO_OLD.into());
    if api().is_none() {
        return too_old();
    }
    match class(c"SCStreamConfiguration") {
        Some(config) if config.instance_method(sel!(setCapturesAudio:)).is_some() => {
            Availability::Ready { picks_apps: true, hears_itself: false }
        }
        _ => too_old(),
    }
}

/// An `NSString`'s text.
fn text(string: &AnyObject) -> String {
    // SAFETY: `UTF8String` answers a C string the string owns, alive at
    // least as long as the string, copied here at once.
    let chars: *const c_char = unsafe { msg_send![string, UTF8String] };
    if chars.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(chars) }.to_string_lossy().into_owned()
}

/// The objects of an `NSArray`.
fn objects(array: &AnyObject) -> Vec<Retained<AnyObject>> {
    // SAFETY: `count` and `objectAtIndex:` on an array, inside its count.
    let count: usize = unsafe { msg_send![array, count] };
    (0..count).filter_map(|i| unsafe { msg_send![array, objectAtIndex: i] }).collect()
}

/// The running applications a person would call apps — those with a place
/// in the Dock — but the one in front, which is the terminal Phosphor is
/// being played in.
pub(super) fn apps() -> Vec<AppInfo> {
    // SAFETY: loading a system framework by its fixed path.
    if unsafe { dlopen(APP_KIT.as_ptr(), RTLD_LAZY) }.is_null() {
        return Vec::new();
    }
    let Some(workspace_class) = class(c"NSWorkspace") else { return Vec::new() };
    // SAFETY: NSWorkspace's documented accessors, each answering an object
    // or nil.
    let workspace: Option<Retained<AnyObject>> = unsafe { msg_send![workspace_class, sharedWorkspace] };
    let Some(workspace) = workspace else { return Vec::new() };
    let running: Option<Retained<AnyObject>> = unsafe { msg_send![&*workspace, runningApplications] };
    let front: Option<Retained<AnyObject>> = unsafe { msg_send![&*workspace, frontmostApplication] };
    let pid = |app: &AnyObject| -> i32 { unsafe { msg_send![app, processIdentifier] } };
    let front = front.map(|app| pid(&app));
    let own = std::process::id() as i32;
    let mut apps = Vec::new();
    for app in running.as_deref().map(objects).unwrap_or_default() {
        // `NSApplicationActivationPolicyRegular`: an app in the Dock.
        let policy: isize = unsafe { msg_send![&*app, activationPolicy] };
        if policy != 0 || Some(pid(&app)) == front || pid(&app) == own {
            continue;
        }
        let id: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, bundleIdentifier] };
        let name: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, localizedName] };
        if let (Some(id), Some(name)) = (id, name) {
            apps.push(AppInfo { id: text(&id), name: text(&name) });
        }
    }
    apps
}

/// An object handed from a completion handler's thread to the one waiting
/// for it.
struct Handed(Option<Retained<AnyObject>>, Option<(isize, String)>);

// SAFETY: the objects handed are immutable descriptions — shareable
// content, an error — that the service itself hands between its threads.
unsafe impl Send for Handed {}

/// An `NSError`'s code and what it says.
fn error_of(error: *mut AnyObject) -> Option<(isize, String)> {
    // SAFETY: an `NSError` or nil, from the service.
    let error = unsafe { error.as_ref() }?;
    let code: isize = unsafe { msg_send![error, code] };
    let words: Option<Retained<AnyObject>> = unsafe { msg_send![error, localizedDescription] };
    Some((code, words.as_deref().map(text).unwrap_or_default()))
}

/// A start that failed, and what failed, in words.
fn failed(what: &str) -> OpenError {
    OpenError::Failed(format!("the computer's sound: {what}"))
}

/// The service's error as a refusal to start.
fn refusal((code, words): (isize, String)) -> OpenError {
    if code == USER_DECLINED {
        OpenError::NotAllowed
    } else {
        failed(&words)
    }
}

/// What can be captured now: the displays and the applications.
fn shareable_content() -> Result<Retained<AnyObject>, OpenError> {
    let content_class = class(c"SCShareableContent").ok_or_else(|| failed("no screen capture here"))?;
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |content: *mut AnyObject, error: *mut AnyObject| {
        // SAFETY: the content or nil, from the service; retained to outlive
        // the call.
        let content = unsafe { Retained::retain(content) };
        let _ = tx.send(Handed(content, error_of(error)));
    });
    // SAFETY: the documented class method, with a handler of its type.
    let _: () = unsafe { msg_send![content_class, getShareableContentWithCompletionHandler: &*handler] };
    match rx.recv_timeout(PATIENCE) {
        Ok(Handed(Some(content), None)) => Ok(content),
        Ok(Handed(_, Some(error))) => Err(refusal(error)),
        _ => Err(failed("the screen capture service did not answer")),
    }
}

/// What a capture's object shares with the capture: the feed into the
/// ring, and why the service stopped it, if it did.
struct Shared {
    feed: Mutex<Feed>,
    stopped: Arc<Mutex<Option<String>>>,
}

/// The ivar the capture object keeps its [`Shared`] in.
const SHARED_IVAR: &CStr = c"phosphorShared";

/// The class of the object the service hands its sound to: registered
/// once, with the two methods the service calls and a `dealloc` that lets
/// go of its [`Shared`].
fn tap_class() -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"PhosphorComputerAudioTap", NSObject::class())
            .expect("the capture's class is registered once");
        builder.add_ivar::<*const c_void>(SHARED_IVAR);
        // SAFETY: each function's types are the method's, as the service
        // calls it.
        unsafe {
            builder.add_method(
                sel!(stream:didOutputSampleBuffer:ofType:),
                did_output as extern "C-unwind" fn(_, _, _, _, _),
            );
            builder.add_method(sel!(stream:didStopWithError:), did_stop as extern "C-unwind" fn(_, _, _, _));
            builder.add_method(sel!(dealloc), dealloc as unsafe extern "C-unwind" fn(_, _));
        }
        for protocol in [c"SCStreamOutput", c"SCStreamDelegate"] {
            if let Some(protocol) = AnyProtocol::get(protocol) {
                builder.add_protocol(protocol);
            }
        }
        builder.register()
    })
}

/// The [`Shared`] an object of [`tap_class`] keeps.
fn shared_of(tap: &AnyObject) -> Option<&Shared> {
    let ivar = tap.class().instance_variable(SHARED_IVAR)?;
    // SAFETY: the ivar is the class's own, of this type, set once before
    // the object is handed to the service and cleared only in `dealloc`;
    // it holds a strong count of the `Shared` all that time.
    let ptr = unsafe { *ivar.load::<*const c_void>(tap) };
    unsafe { ptr.cast::<Shared>().as_ref() }
}

/// The service's sound: one buffer, into the feed.
extern "C-unwind" fn did_output(this: &AnyObject, _: Sel, _stream: *mut AnyObject, buffer: *mut c_void, kind: isize) {
    if kind != AUDIO_OUTPUT || buffer.is_null() {
        return;
    }
    // Nothing may unwind into the service.
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let (Some(api), Some(shared)) = (api(), shared_of(this)) else { return };
        // SAFETY: CoreMedia's documented calls on the buffer the service
        // handed in, which is alive for this call; the block buffer they
        // retain is released before returning.
        unsafe {
            let description = (api.description)((api.format)(buffer));
            let Some(description) = description.as_ref() else { return };
            if description.format_flags & IS_FLOAT == 0 || description.bits_per_channel != 32 {
                return;
            }
            let mut list = BufferList { count: 0, buffers: [AudioBuffer { channels: 0, bytes: 0, data: std::ptr::null_mut() }; 2] };
            let mut block = std::ptr::null_mut();
            let status = (api.buffer_list)(
                buffer,
                std::ptr::null_mut(),
                &raw mut list,
                std::mem::size_of::<BufferList>(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                &raw mut block,
            );
            if status != 0 {
                return;
            }
            // Let go of whatever happens below, a panic in the feed included.
            let _block = Released { object: block, release: api.release };
            let captured = (api.presentation_time)(buffer).seconds();
            let now = (api.clock_time)((api.host_clock)()).seconds();
            let ago = match (now, captured) {
                (Some(now), Some(captured)) => Duration::from_secs_f64((now - captured).clamp(0.0, 1.0)),
                _ => Duration::ZERO,
            };
            let samples = |b: &AudioBuffer| {
                if b.data.is_null() {
                    &[][..]
                } else {
                    std::slice::from_raw_parts(b.data.cast::<f32>(), b.bytes as usize / 4)
                }
            };
            let rate = description.sample_rate.round() as u32;
            let mut feed = shared.feed.lock().unwrap_or_else(PoisonError::into_inner);
            let first = samples(&list.buffers[0]);
            match list.count {
                0 => {}
                1 if list.buffers[0].channels >= 2 => {
                    feed.interleaved(first, list.buffers[0].channels as usize, rate, ago);
                }
                1 => feed.planar(first, first, rate, ago),
                _ => feed.planar(first, samples(&list.buffers[1]), rate, ago),
            }
        }
    }));
}

/// A CoreFoundation object this code was handed retained, released when it
/// goes out of scope — on the way out of a panic as much as a return.
struct Released {
    object: *mut c_void,
    release: unsafe extern "C" fn(*const c_void),
}

impl Drop for Released {
    fn drop(&mut self) {
        if !self.object.is_null() {
            // SAFETY: a retained object, released once, here.
            unsafe { (self.release)(self.object) };
        }
    }
}

/// The service stopped the capture on its own — the permission taken
/// back, the display gone: said, for the screen to show.
extern "C-unwind" fn did_stop(this: &AnyObject, _: Sel, _stream: *mut AnyObject, error: *mut AnyObject) {
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let words = error_of(error).map_or_else(|| "it stopped".to_string(), |(_, words)| words);
        tracing::warn!("Computer audio stopped: {words}");
        if let Some(shared) = shared_of(this) {
            *shared.stopped.lock().unwrap_or_else(PoisonError::into_inner) = Some(words);
        }
    }));
}

/// The object is going: its strong count of the [`Shared`] goes with it.
unsafe extern "C-unwind" fn dealloc(this: &mut AnyObject, _: Sel) {
    if let Some(ivar) = this.class().instance_variable(SHARED_IVAR) {
        // SAFETY: see `shared_of`; the count was made by `Arc::into_raw`.
        let ptr = unsafe { std::mem::replace(ivar.load_mut::<*const c_void>(this), std::ptr::null()) };
        if !ptr.is_null() {
            drop(unsafe { Arc::from_raw(ptr.cast::<Shared>()) });
        }
    }
    // SAFETY: every dealloc ends in its superclass's.
    let _: () = unsafe { msg_send![super(this, NSObject::class()), dealloc] };
}

/// A running capture: stopped, and waited for, when it is dropped.
struct Running {
    stream: Retained<AnyObject>,
    _tap: Retained<AnyObject>,
    _queue: Retained<AnyObject>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let (tx, rx) = mpsc::channel::<()>();
        let handler = RcBlock::new(move |_error: *mut AnyObject| {
            let _ = tx.send(());
        });
        // SAFETY: the documented call, with a handler of its type.
        let _: () = unsafe { msg_send![&*self.stream, stopCaptureWithCompletionHandler: &*handler] };
        let _ = rx.recv_timeout(PATIENCE);
    }
}

/// An `NSArray` of `objects`.
fn array(objects: &[&AnyObject]) -> Option<Retained<AnyObject>> {
    let array_class = class(c"NSArray")?;
    // SAFETY: NSArray's documented constructors.
    match objects {
        [] => unsafe { msg_send![array_class, array] },
        [one] => unsafe { msg_send![array_class, arrayWithObject: *one] },
        _ => None,
    }
}

/// The configuration: sound at `rate`, two channels, Phosphor left out,
/// and the smallest picture the service accepts, once a second.
fn configuration(rate: u32) -> Option<Retained<AnyObject>> {
    let config_class = class(c"SCStreamConfiguration")?;
    // SAFETY: the documented properties, each with its own type.
    unsafe {
        let config: Retained<AnyObject> = msg_send![config_class, new];
        let _: () = msg_send![&*config, setCapturesAudio: Bool::YES];
        let _: () = msg_send![&*config, setExcludesCurrentProcessAudio: Bool::YES];
        let _: () = msg_send![&*config, setSampleRate: rate as isize];
        let _: () = msg_send![&*config, setChannelCount: 2isize];
        let _: () = msg_send![&*config, setWidth: 2usize];
        let _: () = msg_send![&*config, setHeight: 2usize];
        let _: () = msg_send![&*config, setShowsCursor: Bool::NO];
        let once_a_second = CMTime { value: 1, timescale: 1, flags: CMTime::VALID, epoch: 0 };
        let _: () = msg_send![&*config, setMinimumFrameInterval: once_a_second];
        Some(config)
    }
}

/// The filter for `target` on `content`'s first display.
fn filter(content: &AnyObject, target: &Target) -> Result<Retained<AnyObject>, OpenError> {
    // SAFETY: SCShareableContent's documented properties.
    let displays: Option<Retained<AnyObject>> = unsafe { msg_send![content, displays] };
    let display = displays.as_deref().and_then(|d| objects(d).into_iter().next()).ok_or_else(|| failed("no display to record from"))?;
    let none = array(&[]).ok_or_else(|| failed("no arrays"))?;
    let filter_class = class(c"SCContentFilter").ok_or_else(|| failed("no filters"))?;
    // SAFETY: `alloc` then one of the documented initialisers, each given
    // a display and arrays of the kinds it takes.
    let filter: Option<Retained<AnyObject>> = match target {
        Target::Everything => unsafe {
            let fresh: Allocated<AnyObject> = msg_send![filter_class, alloc];
            msg_send![fresh, initWithDisplay: &*display, excludingApplications: &*none, exceptingWindows: &*none]
        },
        Target::App(app) => {
            let running: Option<Retained<AnyObject>> = unsafe { msg_send![content, applications] };
            let found = running.as_deref().map(objects).unwrap_or_default().into_iter().find(|candidate| {
                let id: Option<Retained<AnyObject>> = unsafe { msg_send![&**candidate, bundleIdentifier] };
                id.is_some_and(|id| text(&id) == app.id)
            });
            let found = found.ok_or_else(|| OpenError::NotOpen(app.name.clone()))?;
            let only = array(&[&found]).ok_or_else(|| failed("no arrays"))?;
            unsafe {
                let fresh: Allocated<AnyObject> = msg_send![filter_class, alloc];
                msg_send![fresh, initWithDisplay: &*display, includingApplications: &*only, exceptingWindows: &*none]
            }
        }
    };
    filter.ok_or_else(|| failed("the filter was refused"))
}

pub(super) fn open(rate: u32, target: &Target, convert: &MakeConvert) -> Result<Opened, OpenError> {
    let api = api().ok_or_else(|| OpenError::Failed(TOO_OLD.into()))?;
    // SAFETY: CoreGraphics' documented calls. The request is what puts the
    // system's question in front of the player, the first time only.
    if !unsafe { (api.preflight)() } {
        unsafe { (api.request)() };
        return Err(OpenError::NotAllowed);
    }
    let content = shareable_content()?;
    let filter = filter(&content, target)?;
    let delivered = if SERVICE_RATES.contains(&rate) { rate } else { 48_000 };
    let config = configuration(delivered).ok_or_else(|| failed("no configuration"))?;

    let (sender, receiver, status) = computer_ring(rate);
    let stopped = Arc::new(Mutex::new(None));
    let feed = Feed::new(sender, delivered, rate, Arc::clone(convert));
    let shared = Arc::new(Shared { feed: Mutex::new(feed), stopped: Arc::clone(&stopped) });
    // SAFETY: a new object of the class registered above, its ivar set
    // before anything else sees it.
    let tap: Retained<AnyObject> = unsafe { msg_send![tap_class(), new] };
    if let Some(ivar) = tap.class().instance_variable(SHARED_IVAR) {
        unsafe { *ivar.load_ptr::<*const c_void>(&tap) = Arc::into_raw(shared).cast() };
    }
    let stream_class = class(c"SCStream").ok_or_else(|| failed("no streams"))?;
    // SAFETY: `alloc` then the documented initialiser, the tap as delegate.
    let stream: Option<Retained<AnyObject>> = unsafe {
        let fresh: Allocated<AnyObject> = msg_send![stream_class, alloc];
        msg_send![fresh, initWithFilter: &*filter, configuration: &*config, delegate: &*tap]
    };
    let stream = stream.ok_or_else(|| failed("the stream was refused"))?;
    // A serial queue of its own: the buffers arrive one after another.
    // SAFETY: a new queue, owned (+1) here and kept with the capture.
    let queue = unsafe { Retained::from_raw(dispatch_queue_create(c"phosphor.computer-audio".as_ptr(), std::ptr::null())) }
        .ok_or_else(|| failed("no queue"))?;
    let mut error: *mut AnyObject = std::ptr::null_mut();
    // SAFETY: the documented call: the tap, the audio output, the queue.
    let added: Bool = unsafe {
        msg_send![&*stream, addStreamOutput: &*tap, type: AUDIO_OUTPUT, sampleHandlerQueue: &*queue, error: &mut error]
    };
    if !added.as_bool() {
        return Err(error_of(error).map_or_else(|| failed("the sound output was refused"), refusal));
    }
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |error: *mut AnyObject| {
        let _ = tx.send(Handed(None, error_of(error)));
    });
    // SAFETY: the documented call, with a handler of its type.
    let _: () = unsafe { msg_send![&*stream, startCaptureWithCompletionHandler: &*handler] };
    match rx.recv_timeout(PATIENCE) {
        Ok(Handed(_, None)) => {}
        Ok(Handed(_, Some(error))) => return Err(refusal(error)),
        Err(_) => return Err(failed("the screen capture service did not answer")),
    }
    tracing::info!("Computer audio: {} at {delivered} Hz", target.words());
    let running = Running { stream, _tap: tap, _queue: queue };
    Ok((Capture::new(running, target.clone()).stopped_by(stopped), receiver, status))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every Objective-C call this file makes, checked against the
    /// system's own description of the method: the argument and return
    /// types, which a hand-written call could get wrong and nothing else
    /// would catch before a player's capture. Needs no permission and
    /// starts nothing; skipped on a Mac without the framework.
    #[test]
    fn every_call_matches_the_systems_description_of_it() {
        if !availability().is_ready() {
            return;
        }
        type Obj<'a> = &'a AnyObject;
        // An object answered, as the calls take it into a `Retained`.
        type Answer = *mut AnyObject;
        type Handler<'a> = &'a block2::Block<dyn Fn(*mut AnyObject)>;
        type ContentHandler<'a> = &'a block2::Block<dyn Fn(*mut AnyObject, *mut AnyObject)>;
        let config = class(c"SCStreamConfiguration").unwrap();
        for setter in [sel!(setCapturesAudio:), sel!(setExcludesCurrentProcessAudio:), sel!(setShowsCursor:)] {
            config.verify_sel::<(Bool,), ()>(setter).unwrap();
        }
        config.verify_sel::<(isize,), ()>(sel!(setSampleRate:)).unwrap();
        config.verify_sel::<(isize,), ()>(sel!(setChannelCount:)).unwrap();
        config.verify_sel::<(usize,), ()>(sel!(setWidth:)).unwrap();
        config.verify_sel::<(usize,), ()>(sel!(setHeight:)).unwrap();
        config.verify_sel::<(CMTime,), ()>(sel!(setMinimumFrameInterval:)).unwrap();
        let filter = class(c"SCContentFilter").unwrap();
        filter.verify_sel::<(Obj, Obj, Obj), Answer>(sel!(initWithDisplay:excludingApplications:exceptingWindows:)).unwrap();
        filter.verify_sel::<(Obj, Obj, Obj), Answer>(sel!(initWithDisplay:includingApplications:exceptingWindows:)).unwrap();
        let stream = class(c"SCStream").unwrap();
        stream.verify_sel::<(Obj, Obj, Obj), Answer>(sel!(initWithFilter:configuration:delegate:)).unwrap();
        stream
            .verify_sel::<(Obj, isize, Obj, &mut *mut AnyObject), Bool>(sel!(addStreamOutput:type:sampleHandlerQueue:error:))
            .unwrap();
        stream.verify_sel::<(Handler,), ()>(sel!(startCaptureWithCompletionHandler:)).unwrap();
        stream.verify_sel::<(Handler,), ()>(sel!(stopCaptureWithCompletionHandler:)).unwrap();
        let content = class(c"SCShareableContent").unwrap();
        content.metaclass().verify_sel::<(ContentHandler,), ()>(sel!(getShareableContentWithCompletionHandler:)).unwrap();
        content.verify_sel::<(), Answer>(sel!(displays)).unwrap();
        content.verify_sel::<(), Answer>(sel!(applications)).unwrap();
        let app = class(c"SCRunningApplication").unwrap();
        app.verify_sel::<(), Answer>(sel!(bundleIdentifier)).unwrap();
        // The configuration is made the way a capture makes it.
        assert!(configuration(48_000).is_some());
        // The class the service calls is registered with its methods.
        let tap = tap_class();
        assert!(tap.responds_to(sel!(stream:didOutputSampleBuffer:ofType:)));
        assert!(tap.responds_to(sel!(stream:didStopWithError:)));
    }

    /// A block buffer handed over retained is let go of even when the feed
    /// panics on its way into the ring.
    #[test]
    fn a_buffer_is_released_through_a_panic() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn count(_: *const c_void) {
            RELEASED.fetch_add(1, Ordering::SeqCst);
        }
        let held = std::panic::catch_unwind(|| {
            let _block = Released { object: std::ptr::dangling_mut(), release: count };
            panic!("the feed fell over");
        });
        assert!(held.is_err());
        assert_eq!(RELEASED.load(Ordering::SeqCst), 1, "the buffer leaked through the panic");
    }

    /// The apps a player can choose from, as the system lists them: each
    /// with an identifier and a name, and not the terminal in front.
    #[test]
    fn the_running_apps_are_listed_without_asking_permission() {
        if !availability().is_ready() {
            return;
        }
        for app in apps() {
            assert!(!app.id.is_empty() && !app.name.is_empty(), "{app:?}");
        }
    }

    /// A real capture of everything the computer plays, for a few seconds:
    /// run by hand on a Mac, with sound playing — the first run makes the
    /// system ask for Screen Recording.
    /// `cargo test -p phosphor-core real_capture -- --ignored --nocapture`
    #[test]
    #[ignore = "records this Mac's sound; asks for Screen Recording the first time"]
    fn real_capture() {
        let rate = 44_100;
        let convert = super::super::feed::tests::sinc();
        let (capture, mut receiver, status) = match open(rate, &Target::Everything, &convert) {
            Ok(opened) => opened,
            Err(e) => panic!("did not start: {e:?}"),
        };
        let mut block = vec![0.0f32; 2 * 512];
        let mut loudest = 0.0f32;
        for _ in 0..(3 * rate as usize / 512) {
            std::thread::sleep(Duration::from_secs_f64(512.0 / f64::from(rate)));
            receiver.pop_block(&mut block, Duration::ZERO);
            loudest = block.iter().fold(loudest, |m, s| m.max(s.abs()));
        }
        let late = status.round_trip.load(std::sync::atomic::Ordering::Relaxed);
        println!(
            "loudest {loudest:.3} · arrives {late} frames ({:.1} ms) late · underruns {}",
            f64::from(late) * 1000.0 / f64::from(rate),
            status.underruns.load(std::sync::atomic::Ordering::Relaxed),
        );
        drop(capture);
    }
}
