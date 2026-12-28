//! C entry points. Callers own live handles, NUL-terminated UTF-8 inputs and
//! correctly sized arrays for the duration of a call. See silantui.h.
mod experiment;
mod llm;
mod output;
mod progress;
mod prompt;
mod report;
use output::Output;
use silantui::{Level, LogFile, ModernLogger};
use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char},
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
thread_local! {
    static ERROR:RefCell<CString>=RefCell::default();
    static STRING:RefCell<CString>=RefCell::default();
}

#[unsafe(no_mangle)]
extern "C" fn silantui_last_error() -> *const c_char {
    ERROR.with(|v| v.borrow().as_ptr())
}
#[unsafe(no_mangle)]
extern "C" fn silantui_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

fn guard<T>(failure: T, f: impl FnOnce() -> Result<T>) -> T {
    let message = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(value)) => return value,
        Ok(Err(error)) => error.to_string(),
        Err(_) => "SilanTUI internal panic".into(),
    };
    ERROR.with(|v| *v.borrow_mut() = CString::new(message.replace('\0', "�")).unwrap_or_default());
    failure
}
fn call(f: impl FnOnce() -> Result<()>) -> i32 {
    guard(-1, || {
        f()?;
        Ok(0)
    })
}
fn owned<T>(f: impl FnOnce() -> Result<T>) -> *mut T {
    guard(std::ptr::null_mut(), || Ok(Box::into_raw(Box::new(f()?))))
}
fn string(f: impl FnOnce() -> Result<String>) -> *const c_char {
    guard(std::ptr::null(), || {
        let s = CString::new(f()?)?;
        Ok(STRING.with(|v| {
            *v.borrow_mut() = s;
            v.borrow().as_ptr()
        }))
    })
}
fn get<T>(p: Option<&T>) -> Result<&T> {
    p.ok_or_else(|| "Null handle".into())
}
fn lock<T>(p: Option<&Mutex<T>>) -> Result<MutexGuard<'_, T>> {
    get(p)?.lock().map_err(|_| "Handle unavailable".into())
}
// SAFETY: all pointers come from the C API. Except for explicitly nullable
// arguments, strings must be readable through the first NUL and arrays through n.
type Str = *const c_char;
fn text<'a>(p: Str) -> Result<&'a str> {
    if p.is_null() {
        return Err("Expected UTF-8 string".into());
    }
    Ok(unsafe { CStr::from_ptr(p) }.to_str()?)
}
fn optional<'a>(p: Str) -> Result<Option<&'a str>> {
    if p.is_null() {
        Ok(None)
    } else {
        Ok(Some(text(p)?))
    }
}
fn array<'a, T>(p: *const T, n: usize) -> Result<&'a [T]> {
    if n == 0 {
        return Ok(&[]);
    }
    if p.is_null() || n > isize::MAX as usize / std::mem::size_of::<T>() {
        return Err("Invalid array".into());
    }
    Ok(unsafe { std::slice::from_raw_parts(p, n) })
}
macro_rules! release {
    ($name:ident, $ty:ty) => {
        #[unsafe(no_mangle)]
        extern "C" fn $name(p: *mut $ty) {
            if !p.is_null() {
                // SAFETY: the matching constructor transferred this Box exactly once.
                call(|| {
                    drop(unsafe { Box::from_raw(p) });
                    Ok(())
                });
            }
        }
    };
}
use release;

#[repr(C)]
struct Options {
    name: Str,
    level: i32,
    log_file: Str,
    max_bytes: u64,
    backup_count: usize,
    persist: i32,
    to_stderr: i32,
}
#[unsafe(no_mangle)]
extern "C" fn silantui_defaults() -> Options {
    Options {
        name: c"app".as_ptr(),
        level: 1,
        log_file: std::ptr::null(),
        max_bytes: 5 * 1024 * 1024,
        backup_count: 3,
        persist: 1,
        to_stderr: 0,
    }
}
fn open(options: Option<&Options>, resume: Option<&str>) -> Result<Output> {
    let defaults = silantui_defaults();
    let o = options.unwrap_or(&defaults);
    let level = *[
        Level::Debug,
        Level::Info,
        Level::Warning,
        Level::Error,
        Level::Critical,
    ]
    .get(o.level as usize)
    .ok_or("Invalid log level")?;
    let mut log = ModernLogger::new(Vec::new(), level);
    log.name = optional(o.name)?.unwrap_or("app").into();
    if let Some(path) = resume {
        log.restore(LogFile::resume(
            Path::new(path),
            o.max_bytes,
            o.backup_count,
        )?);
    } else if o.persist != 0 {
        log.file = match optional(o.log_file)? {
            Some(path) => Some(Arc::new(LogFile::new(path, o.max_bytes, o.backup_count)?)),
            None => LogFile::default_run(o.max_bytes, o.backup_count),
        };
    }
    Ok(Output::new(log, o.to_stderr != 0))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_logger_new(options: Option<&Options>) -> *mut Output {
    owned(|| open(options, None))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_resume(path: Str, options: Option<&Options>) -> *mut Output {
    owned(|| open(options, Some(text(path)?)))
}
release!(silantui_logger_free, Output);

type Logger<'a> = Option<&'a Output>;
#[unsafe(no_mangle)]
extern "C" fn silantui_log_path(p: Logger) -> Str {
    string(|| {
        Ok(get(p)?
            .lock()?
            .log
            .file
            .as_ref()
            .map(|f| f.path().to_string_lossy().into_owned())
            .unwrap_or_default())
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_current_chapter(p: Logger) -> Str {
    string(|| Ok(get(p)?.lock()?.log.current_chapter().into()))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_current_subsection(p: Logger) -> Str {
    string(|| Ok(get(p)?.lock()?.log.current_subsection().into()))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_heading_number(p: Logger) -> Str {
    string(|| Ok(get(p)?.lock()?.log.heading_number()))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_current_section(p: Logger) -> Str {
    string(|| Ok(get(p)?.lock()?.log.current_section().into()))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_name(p: Logger) -> Str {
    string(|| Ok(get(p)?.lock()?.log.name.clone()))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_set_name(p: Logger, name: Str) -> i32 {
    call(|| {
        get(p)?.lock()?.log.name = text(name)?.into();
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_step_number(p: Logger) -> usize {
    guard(usize::MAX, || Ok(get(p)?.lock()?.log.step_number()))
}

macro_rules! message {
    ($name:ident,$method:ident) => {
        #[unsafe(no_mangle)]
        extern "C" fn $name(p: Logger, message: Str) -> i32 {
            call(|| {
                let msg = text(message)?;
                Ok(get(p)?.render(|log| log.$method(msg))?)
            })
        }
    };
}
message!(silantui_debug, debug);
message!(silantui_info, info);
message!(silantui_warning, warning);
message!(silantui_error, error);
message!(silantui_critical, critical);
message!(silantui_exception, error);
message!(silantui_highlight, highlight);
message!(silantui_success, success);
message!(silantui_stage, stage);
message!(silantui_chapter, chapter);
message!(silantui_section, section);
message!(silantui_subsection, subsection);
message!(silantui_step, step);

#[unsafe(no_mangle)]
extern "C" fn silantui_begin_step(p: Logger, message: Str, next: Str) -> i32 {
    call(|| {
        Ok(get(p)?
            .lock()?
            .step(Some((text(message)?, optional(next)?)), false)?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_end_step(p: Logger, success: i32) -> i32 {
    call(|| Ok(get(p)?.lock()?.step(None, success != 0)?))
}
message!(silantui_error_box, error_box);
message!(silantui_gradient_text, gradient_text);

#[unsafe(no_mangle)]
extern "C" fn silantui_print(p: Logger, message: Str) -> i32 {
    call(|| {
        let msg = text(message)?;
        Ok(get(p)?.render(|l| {
            l.print(&silantui::LogLayout::new(l.surface()).block(&l.surface().markup(msg)))
        })?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_banner(
    p: Logger,
    name: Str,
    title: Str,
    description: Str,
    font: Str,
) -> i32 {
    call(|| {
        let (n, t, d, f) = (
            text(name)?,
            text(title)?,
            text(description)?,
            optional(font)?.unwrap_or("slant"),
        );
        Ok(get(p)?.render(|l| l.banner(n, t, d, f))?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_info_panel(p: Logger, title: Str, message: Str) -> i32 {
    call(|| {
        let (title, msg) = (text(title)?, text(message)?);
        Ok(get(p)?.render(|l| l.info_panel(title, msg))?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_file_saved(p: Logger, path: Str, name: Str) -> i32 {
    call(|| {
        let (path, name) = (Path::new(text(path)?), optional(name)?);
        Ok(get(p)?.render(|l| l.file_saved(path, name))?)
    })
}
