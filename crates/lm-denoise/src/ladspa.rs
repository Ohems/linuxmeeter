//! The LADSPA C interface around [`Denoiser`]; layout from `ladspa.h`.

use std::ffi::{c_char, c_int, c_ulong, c_void};
use std::ptr::{null, null_mut};

use crate::Denoiser;

type Handle = *mut c_void;

#[repr(C)]
struct PortRangeHint {
    descriptor: c_int,
    lower: f32,
    upper: f32,
}

#[repr(C)]
struct Descriptor {
    unique_id: c_ulong,
    label: *const c_char,
    properties: c_int,
    name: *const c_char,
    maker: *const c_char,
    copyright: *const c_char,
    port_count: c_ulong,
    port_descriptors: *const c_int,
    port_names: *const *const c_char,
    port_range_hints: *const PortRangeHint,
    implementation_data: *mut c_void,
    instantiate: Option<unsafe extern "C" fn(*const Descriptor, c_ulong) -> Handle>,
    connect_port: Option<unsafe extern "C" fn(Handle, c_ulong, *mut f32)>,
    activate: Option<unsafe extern "C" fn(Handle)>,
    run: Option<unsafe extern "C" fn(Handle, c_ulong)>,
    run_adding: Option<unsafe extern "C" fn(Handle, c_ulong)>,
    set_run_adding_gain: Option<unsafe extern "C" fn(Handle, f32)>,
    deactivate: Option<unsafe extern "C" fn(Handle)>,
    cleanup: Option<unsafe extern "C" fn(Handle)>,
}

const INPUT: c_int = 1;
const OUTPUT: c_int = 2;
const CONTROL: c_int = 4;
const AUDIO: c_int = 8;
const HINT_TOGGLED: c_int = 0x4;
const HINT_DEFAULT_0: c_int = 0x200;

const PORTS: usize = 5;
const IN_L: usize = 0;
const IN_R: usize = 1;
const OUT_L: usize = 2;
const OUT_R: usize = 3;
const ENABLED: usize = 4;

struct Shared<T>(T);
// SAFETY: only ever read, and every pointer in it is to a static.
unsafe impl<T> Sync for Shared<T> {}

static PORT_DESCRIPTORS: [c_int; PORTS] =
    [INPUT | AUDIO, INPUT | AUDIO, OUTPUT | AUDIO, OUTPUT | AUDIO, INPUT | CONTROL];
static PORT_NAMES: Shared<[*const c_char; PORTS]> = Shared([
    c"in_l".as_ptr(),
    c"in_r".as_ptr(),
    c"out_l".as_ptr(),
    c"out_r".as_ptr(),
    c"enabled".as_ptr(),
]);
const NO_HINT: PortRangeHint = PortRangeHint { descriptor: 0, lower: 0.0, upper: 0.0 };
static PORT_HINTS: [PortRangeHint; PORTS] = [
    NO_HINT,
    NO_HINT,
    NO_HINT,
    NO_HINT,
    PortRangeHint { descriptor: HINT_TOGGLED | HINT_DEFAULT_0, lower: 0.0, upper: 1.0 },
];

static DESCRIPTOR: Shared<Descriptor> = Shared(Descriptor {
    unique_id: 0x4c4d44, // "LMD"
    label: c"denoise".as_ptr(),
    properties: 0,
    name: c"linuxmeeter noise suppression (RNNoise)".as_ptr(),
    maker: c"linuxmeeter".as_ptr(),
    copyright: c"GPL-3.0-or-later; RNNoise: BSD-3-Clause".as_ptr(),
    port_count: PORTS as c_ulong,
    port_descriptors: PORT_DESCRIPTORS.as_ptr(),
    port_names: PORT_NAMES.0.as_ptr(),
    port_range_hints: PORT_HINTS.as_ptr(),
    implementation_data: null_mut(),
    instantiate: Some(instantiate),
    connect_port: Some(connect_port),
    activate: Some(activate),
    run: Some(run),
    run_adding: None,
    set_run_adding_gain: None,
    deactivate: None,
    cleanup: Some(cleanup),
});

struct Plugin {
    denoiser: Denoiser,
    ports: [*mut f32; PORTS],
}

unsafe extern "C" fn instantiate(_: *const Descriptor, rate: c_ulong) -> Handle {
    let plugin = Plugin { denoiser: Denoiser::new(rate as u32), ports: [null_mut(); PORTS] };
    Box::into_raw(Box::new(plugin)).cast()
}

unsafe extern "C" fn connect_port(handle: Handle, port: c_ulong, data: *mut f32) {
    // SAFETY: the host passes the handle from `instantiate`.
    let plugin = unsafe { &mut *handle.cast::<Plugin>() };
    if let Some(p) = plugin.ports.get_mut(port as usize) {
        *p = data;
    }
}

unsafe extern "C" fn activate(handle: Handle) {
    // SAFETY: as above.
    unsafe { &mut *handle.cast::<Plugin>() }.denoiser.rest();
}

unsafe extern "C" fn run(handle: Handle, count: c_ulong) {
    // SAFETY: the host passes the handle from `instantiate`, and connected
    // audio ports hold `count` samples. In- and outputs may be the same
    // buffers, so they are only touched through raw pointers, input first.
    unsafe {
        let Plugin { denoiser, ports } = &mut *handle.cast::<Plugin>();
        let read = |port: usize, i: usize| if ports[port].is_null() { 0.0 } else { *ports[port].add(i) };
        let write = |port: usize, i: usize, v: f32| {
            if !ports[port].is_null() {
                *ports[port].add(i) = v;
            }
        };
        let on = read(ENABLED, 0) > 0.5;
        denoiser.prime();
        for i in 0..count as usize {
            let dry = [read(IN_L, i), read(IN_R, i)];
            let out = if denoiser.idle(on) { dry } else { denoiser.tick(on, dry) };
            write(OUT_L, i, out[0]);
            write(OUT_R, i, out[1]);
        }
        if denoiser.idle(on) {
            denoiser.rest();
        }
    }
}

unsafe extern "C" fn cleanup(handle: Handle) {
    // SAFETY: the host calls this once, with the handle from `instantiate`.
    drop(unsafe { Box::from_raw(handle.cast::<Plugin>()) });
}

/// The plugin's entry point; there is one plugin in this library.
#[no_mangle]
extern "C" fn ladspa_descriptor(index: c_ulong) -> *const c_void {
    if index == 0 {
        (&raw const DESCRIPTOR.0).cast()
    } else {
        null()
    }
}
