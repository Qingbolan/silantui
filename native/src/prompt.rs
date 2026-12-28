//! Prompt results use the caller's indices. No allocation crosses the ABI.
use super::{Logger, Result, Str, array, get, guard, optional, string, text};
use silantui::{Answer, Question};

fn choices(labels: *const Str, n: usize) -> Result<Vec<String>> {
    array(labels, n)?
        .iter()
        .map(|s| Ok(text(*s)?.to_owned()))
        .collect()
}
fn ask(log: Logger, q: Question, hint: Str) -> Result<Answer> {
    Ok(get(log)?.prompt(q.with_hint(optional(hint)?.unwrap_or("")))?)
}

#[unsafe(no_mangle)]
extern "C" fn silantui_confirm(log: Logger, title: Str, default: i32, hint: Str) -> i32 {
    guard(-1, || {
        let default = match default {
            -1 => None,
            0 => Some(false),
            1 => Some(true),
            _ => return Err("Expected -1, 0 or 1".into()),
        };
        let Answer::Confirm(v) = ask(log, Question::confirm(text(title)?, default)?, hint)? else {
            unreachable!()
        };
        Ok(i32::from(v))
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_ask(log: Logger, title: Str, default: Str, hint: Str) -> Str {
    string(|| {
        let Answer::Text(v) = ask(
            log,
            Question::text(text(title)?, optional(default)?.map(str::to_owned))?,
            hint,
        )?
        else {
            unreachable!()
        };
        Ok(v)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_select(
    log: Logger,
    title: Str,
    labels: *const Str,
    n: usize,
    default: usize,
    hint: Str,
) -> usize {
    guard(usize::MAX, || {
        let q = Question::select(
            text(title)?,
            choices(labels, n)?,
            (default != usize::MAX).then_some(default),
        )?;
        let Answer::Selected(i) = ask(log, q, hint)? else {
            unreachable!()
        };
        Ok(i)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_multiselect(
    log: Logger,
    title: Str,
    labels: *const Str,
    n: usize,
    defaults: *const usize,
    count: usize,
    min: usize,
    max: usize,
    hint: Str,
    out: *mut usize,
) -> usize {
    guard(usize::MAX, || {
        if out.is_null() || (defaults.is_null() && count != 0) || count > n {
            return Err("Invalid prompt buffer".into());
        }
        let default = if defaults.is_null() {
            None
        } else {
            Some(array(defaults, count)?.to_vec())
        };
        let q = Question::multiselect(
            text(title)?,
            choices(labels, n)?,
            default,
            min,
            (max != usize::MAX).then_some(max),
        )?;
        let Answer::Multiple(indices) = ask(log, q, hint)? else {
            unreachable!()
        };
        // SAFETY: out has space for n indices, and the selection is a subset of n.
        unsafe { std::ptr::copy_nonoverlapping(indices.as_ptr(), out, indices.len()) };
        Ok(indices.len())
    })
}
