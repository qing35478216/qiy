//! JS bindings for `src/time.js`: generated from the signatures in `port.rs` by rust-anything.
//! Regenerate with `rust-anything refresh` after changing them.

use napi_derive::napi;

pub mod js;
pub mod port;
pub mod wire;

#[allow(unused_imports)]
use serde_json::Value;
pub mod utf16;

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into())
}

#[allow(dead_code)]
fn run<T>(f: impl FnOnce() -> Result<T, String>) -> napi::Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result.map_err(napi::Error::from_reason),
        Err(payload) => Err(napi::Error::from_reason(format!(
            "Rust panic: {}",
            panic_message(&*payload)
        ))),
    }
}

/// `hourToTimeIndex`.
#[napi(js_name = "hourToTimeIndex")]
pub fn hour_to_time_index(hour: f64) -> napi::Result<String> {
    run(move || {
        let out = port::hour_to_time_index(hour)?;
        crate::js::to_json(&out)
    })
}

/// `timeIndexToStartHour`.
#[napi(js_name = "timeIndexToStartHour")]
pub fn time_index_to_start_hour(time_index: f64) -> napi::Result<String> {
    run(move || {
        let out = port::time_index_to_start_hour(time_index)?;
        crate::js::to_json(&out)
    })
}

/// `parseDate`.
#[napi(js_name = "parseDate")]
pub fn parse_date(date_str: String) -> napi::Result<String> {
    run(move || {
        let date_str = crate::js::from_json(&date_str)?;
        let out = port::parse_date(date_str)?;
        crate::js::to_json(&out)
    })
}

/// `equationOfTime`.
#[napi(js_name = "equationOfTime")]
pub fn equation_of_time(year: f64, month: f64, day: f64) -> napi::Result<String> {
    run(move || {
        let out = port::equation_of_time(year, month, day)?;
        crate::js::to_json(&out)
    })
}

/// `isChinaDST`.
#[napi(js_name = "isChinaDST")]
pub fn is_china_dst(year: String, month: String, day: String) -> napi::Result<String> {
    run(move || {
        let year = crate::js::from_json(&year)?;
        let month = crate::js::from_json(&month)?;
        let day = crate::js::from_json(&day)?;
        let out = port::is_china_dst(year, month, day)?;
        crate::js::to_json(&out)
    })
}

/// `toTrueSolarTime`.
#[napi(js_name = "toTrueSolarTime")]
pub fn to_true_solar_time(arg0: String) -> napi::Result<String> {
    run(move || {
        let arg0 = crate::js::from_json(&arg0)?;
        let out = port::to_true_solar_time(arg0)?;
        crate::js::to_json(&out)
    })
}

// ---- the binary wire ------------------------------------------------------------------------

type WireBuffers = (
    napi::bindgen_prelude::Uint8Array,
    napi::bindgen_prelude::Uint8Array,
    napi::bindgen_prelude::Uint32Array,
);

thread_local! {
    static WIRE: std::cell::RefCell<Option<WireBuffers>> = const { std::cell::RefCell::new(None) };
    static PENDING: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    static SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Registers the argument, result and argument-length buffers `index.cjs` uses.
#[napi(js_name = "rustAnythingWireInit")]
pub fn rust_anything_wire_init(
    input: napi::bindgen_prelude::Uint8Array,
    output: napi::bindgen_prelude::Uint8Array,
    len: napi::bindgen_prelude::Uint32Array,
) {
    WIRE.with(|w| *w.borrow_mut() = Some((input, output, len)));
}

/// Copies a result that did not fit into the (now larger) result buffer.
#[napi(js_name = "rustAnythingWireFlush")]
pub fn rust_anything_wire_flush() -> f64 {
    let bytes = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
    WIRE.with(|w| {
        let mut w = w.borrow_mut();
        let Some((_, output, _)) = w.as_mut() else {
            return -1.0;
        };
        // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
        let out = unsafe { output.as_mut() };
        let n = bytes.len().min(out.len());
        out[..n].copy_from_slice(&bytes[..n]);
        n as f64
    })
}

/// Reads the argument bytes (`wLen[0]` of them), runs `f`, and writes its result; a negative
/// return is the size of a result that did not fit, kept for `rustAnythingWireFlush`.
fn wire_io(
    f: impl FnOnce(&mut wire::Reader, &mut wire::Writer) -> Result<(), String>,
) -> napi::Result<f64> {
    WIRE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some((input, output, len)) = guard.as_mut() else {
            return Err(napi::Error::from_reason(
                "rust-anything: the wire buffers are not registered",
            ));
        };
        let len = (len.first().copied().unwrap_or(0) as usize).min(input.len());
        let mut w = wire::Writer(SCRATCH.with(|s| std::mem::take(&mut *s.borrow_mut())));
        w.0.clear();
        let result = run(|| f(&mut wire::Reader::new(&input[..len]), &mut w));
        let keep = |w: wire::Writer| SCRATCH.with(|s| *s.borrow_mut() = w.0);
        match result {
            // A result of another shape than the TS type: JS runs the call through JSON.
            Err(e) if e.reason.starts_with(wire::MISMATCH) => {
                keep(w);
                return Ok(f64::NAN);
            }
            Err(e) => {
                keep(w);
                let mut m = wire::Writer::default();
                m.string16(&e.reason);
                // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
                let out = unsafe { output.as_mut() };
                if m.0.len() > out.len() {
                    return Err(e);
                }
                out[..m.0.len()].copy_from_slice(&m.0);
                return Ok(f64::INFINITY);
            }
            Ok(()) => {}
        }
        // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
        let out = unsafe { output.as_mut() };
        let n = w.0.len();
        if n > out.len() {
            PENDING.with(|p| *p.borrow_mut() = w.0);
            return Ok(-(n as f64));
        }
        out[..n].copy_from_slice(&w.0);
        keep(w);
        Ok(n as f64)
    })
}

static S_HOUR_TO_TIME_INDEX_OUT: wire::Schema = wire::Schema::Dyn;

/// `hourToTimeIndex` over the binary wire.
#[napi(js_name = "hourToTimeIndexWire")]
pub fn hour_to_time_index_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let hour: f64 = r.f64()?;
        let out = &port::hour_to_time_index(hour)?;
        wire::write_value(w, out, &S_HOUR_TO_TIME_INDEX_OUT)?;
        Ok(())
    })
}

static S_TIME_INDEX_TO_START_HOUR_OUT: wire::Schema = wire::Schema::Dyn;

/// `timeIndexToStartHour` over the binary wire.
#[napi(js_name = "timeIndexToStartHourWire")]
pub fn time_index_to_start_hour_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let time_index: f64 = r.f64()?;
        let out = &port::time_index_to_start_hour(time_index)?;
        wire::write_value(w, out, &S_TIME_INDEX_TO_START_HOUR_OUT)?;
        Ok(())
    })
}

static S_PARSE_DATE_0: wire::Schema = wire::Schema::Dyn;
static S_PARSE_DATE_OUT: wire::Schema = wire::Schema::Obj(&[
    ("year", wire::Schema::Num),
    ("month", wire::Schema::Num),
    ("day", wire::Schema::Num),
]);

/// `parseDate` over the binary wire.
#[napi(js_name = "parseDateWire")]
pub fn parse_date_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let date_str: serde_json::Value = wire::read_value(r, &S_PARSE_DATE_0)?;
        let out = &port::parse_date(date_str)?;
        wire::write_value(w, out, &S_PARSE_DATE_OUT)?;
        Ok(())
    })
}

static S_EQUATION_OF_TIME_OUT: wire::Schema = wire::Schema::Dyn;

/// `equationOfTime` over the binary wire.
#[napi(js_name = "equationOfTimeWire")]
pub fn equation_of_time_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let year: f64 = r.f64()?;
        let month: f64 = r.f64()?;
        let day: f64 = r.f64()?;
        let out = &port::equation_of_time(year, month, day)?;
        wire::write_value(w, out, &S_EQUATION_OF_TIME_OUT)?;
        Ok(())
    })
}

static S_IS_CHINA_DST_0: wire::Schema = wire::Schema::Dyn;
static S_IS_CHINA_DST_1: wire::Schema = wire::Schema::Dyn;
static S_IS_CHINA_DST_2: wire::Schema = wire::Schema::Dyn;
static S_IS_CHINA_DST_OUT: wire::Schema = wire::Schema::Dyn;

/// `isChinaDST` over the binary wire.
#[napi(js_name = "isChinaDSTWire")]
pub fn is_china_dst_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let year: serde_json::Value = wire::read_value(r, &S_IS_CHINA_DST_0)?;
        let month: serde_json::Value = wire::read_value(r, &S_IS_CHINA_DST_1)?;
        let day: serde_json::Value = wire::read_value(r, &S_IS_CHINA_DST_2)?;
        let out = &port::is_china_dst(year, month, day)?;
        wire::write_value(w, out, &S_IS_CHINA_DST_OUT)?;
        Ok(())
    })
}

static S_TO_TRUE_SOLAR_TIME_0: wire::Schema = wire::Schema::Dyn;
static S_TO_TRUE_SOLAR_TIME_OUT: wire::Schema = wire::Schema::Obj(&[
    ("dateStr", wire::Schema::Str16),
    ("hour", wire::Schema::Num),
    ("minute", wire::Schema::Num),
    ("totalOffsetMinutes", wire::Schema::Num),
    ("breakdown", wire::Schema::Dyn),
    ("crossedDay", wire::Schema::Bool),
]);

/// `toTrueSolarTime` over the binary wire.
#[napi(js_name = "toTrueSolarTimeWire")]
pub fn to_true_solar_time_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let arg0: serde_json::Value = wire::read_value(r, &S_TO_TRUE_SOLAR_TIME_0)?;
        let out = &port::to_true_solar_time(arg0)?;
        wire::write_value(w, out, &S_TO_TRUE_SOLAR_TIME_OUT)?;
        Ok(())
    })
}
