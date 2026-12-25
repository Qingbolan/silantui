use super::*;
use output::Experiment;
use report::{Field, fields};
use silantui::Metric;

#[repr(C)]
struct Value {
    name: Str,
    value: Str,
    style: Str,
}
fn metrics(values: *const Value, n: usize) -> Result<Vec<Metric>> {
    array(values, n)?
        .iter()
        .map(|v| {
            Ok(Metric::new(
                text(v.name)?,
                text(v.value)?,
                optional(v.style)?.unwrap_or_default(),
            ))
        })
        .collect()
}
#[unsafe(no_mangle)]
extern "C" fn silantui_label(p: Logger, label: Str, message: Str, style: Str) -> i32 {
    call(|| {
        let (label, message, style) = (text(label)?, text(message)?, optional(style)?);
        Ok(get(p)?.render(|l| l.label(label, message, style))?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_metrics(p: Logger, values: *const Value, n: usize) -> i32 {
    call(|| {
        let fields = metrics(values, n)?;
        Ok(get(p)?.render(|l| l.metrics(&fields))?)
    })
}
type Handle<'a> = Option<&'a Mutex<Experiment>>;
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_new(
    p: Logger,
    title: Str,
    interactive: i32,
) -> *mut Mutex<Experiment> {
    owned(|| {
        Ok(Mutex::new(Experiment::open(
            get(p)?,
            optional(title)?.unwrap_or("Experiment"),
            interactive != 0,
        )?))
    })
}
release!(silantui_experiment_free, Mutex<Experiment>);
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_stop(p: Handle) -> i32 {
    call(|| Ok(lock(p)?.stop()?))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_refresh(p: Handle) -> i32 {
    call(|| Ok(lock(p)?.change(|_| Ok(()))?))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_style(p: Handle, label: Str, style: Str) -> i32 {
    call(|| {
        let (label, style) = (text(label)?, text(style)?);
        Ok(lock(p)?.change(|v| v.style(label, style))?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_metrics(p: Handle, values: *const Value, n: usize) -> i32 {
    call(|| {
        let fields = metrics(values, n)?;
        Ok(lock(p)?.change(|v| v.metrics(fields))?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_round(
    p: Handle,
    name: Str,
    correct: u64,
    total: u64,
    values: *const Field,
    n: usize,
) -> i32 {
    call(|| {
        let name = text(name)?;
        let fields = fields(values, n)?;
        Ok(lock(p)?.change(|v| v.round(name, correct, total, fields))?)
    })
}
fn strings(values: &[Str]) -> Result<Vec<String>> {
    values.iter().map(|p| Ok(text(*p)?.to_owned())).collect()
}
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_details(
    p: Handle,
    title: Str,
    columns: *const Str,
    width: usize,
    cells: *const Str,
    count: usize,
    preview: usize,
) -> i32 {
    call(|| {
        if width == 0 {
            return Err("Missing columns".into());
        }
        let name = text(title)?;
        let headers = strings(array(columns, width)?)?;
        let rows = array(cells, width.checked_mul(count).ok_or("Too many rows")?)?
            .chunks_exact(width)
            .map(strings)
            .collect::<Result<_>>()?;
        Ok(lock(p)?.change(|v| v.details(name, headers, rows, preview))?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_expand(p: Handle, expanded: i32) -> i32 {
    call(|| {
        Ok(lock(p)?.change(|v| {
            v.expand(expanded != 0);
            Ok(())
        })?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_toggle(p: Handle) -> i32 {
    call(|| {
        Ok(lock(p)?.change(|v| {
            v.expand(!v.expanded());
            Ok(())
        })?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_page(p: Handle, delta: i32) -> i32 {
    call(|| {
        Ok(lock(p)?.change(|v| {
            v.page(delta);
            Ok(())
        })?)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_experiment_record(p: Handle, line: Str) -> i32 {
    call(|| {
        let line = text(line)?;
        Ok(lock(p)?.record(line)?)
    })
}
