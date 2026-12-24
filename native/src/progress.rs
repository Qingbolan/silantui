use super::*;
use output::Task;
use silantui::{ProgressGroups, ProgressState};

#[repr(C)]
struct Group {
    name: Str,
    total: u64,
}
type Groups<'a> = Option<&'a ProgressGroups>;
type Progress<'a> = Option<&'a Mutex<Task>>;
#[unsafe(no_mangle)]
extern "C" fn silantui_groups_new(
    title: Str,
    rows: *const Group,
    n: usize,
    unit: Str,
    metric: Str,
    label: Str,
) -> *mut ProgressGroups {
    owned(|| {
        let groups = array(rows, n)?
            .iter()
            .map(|row| Ok((text(row.name)?.to_owned(), row.total)))
            .collect::<Result<_>>()?;
        Ok(ProgressGroups::new(
            text(title)?,
            groups,
            optional(unit)?.unwrap_or("items"),
            optional(metric)?.unwrap_or("Count"),
        )?
        .with_label(optional(label)?.unwrap_or("Group")))
    })
}
release!(silantui_groups_free, ProgressGroups);
#[unsafe(no_mangle)]
extern "C" fn silantui_groups_advance(p: Groups, name: Str, value: u64) -> i32 {
    call(|| Ok(get(p)?.advance(text(name)?, value)?))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_groups_size(p: Groups) -> usize {
    guard(usize::MAX, || Ok(get(p)?.len()))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_groups_count(
    p: Groups,
    index: usize,
    done: Option<&mut u64>,
    metric: Option<&mut u64>,
) -> Str {
    string(|| {
        let (name, d, m) = get(p)?
            .counts()
            .into_iter()
            .nth(index)
            .ok_or("Invalid group index")?;
        if let Some(out) = done {
            *out = d
        }
        if let Some(out) = metric {
            *out = m
        }
        Ok(name)
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_progress(p: Logger, total: u64, description: Str) -> *mut Mutex<Task> {
    silantui_progress_bar(p, total, description, 0)
}
#[unsafe(no_mangle)]
extern "C" fn silantui_tmp_progress(p: Logger, total: u64, description: Str) -> *mut Mutex<Task> {
    silantui_progress_bar(p, total, description, 1)
}
#[unsafe(no_mangle)]
extern "C" fn silantui_progress_bar(
    p: Logger,
    total: u64,
    description: Str,
    transient: i32,
) -> *mut Mutex<Task> {
    owned(|| {
        Ok(Mutex::new(Task::new(
            get(p)?,
            ProgressState::new(
                total,
                optional(description)?.unwrap_or("Processing"),
                transient != 0,
            ),
        )?))
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_group_progress(p: Logger, total: u64, groups: Groups) -> *mut Mutex<Task> {
    owned(|| {
        Ok(Mutex::new(Task::new(
            get(p)?,
            ProgressState::grouped(total, get(groups)?.clone())?,
        )?))
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_resume_progress(p: Logger, out: Option<&mut *mut Mutex<Task>>) -> i32 {
    call(|| {
        let dest = out.ok_or("Missing progress output")?;
        *dest = std::ptr::null_mut();
        let output = get(p)?;
        let pending = output.lock()?.log.file.as_ref().and_then(|f| f.pending());
        if let Some(state) = pending {
            *dest = Box::into_raw(Box::new(Mutex::new(Task::new(output, state)?)));
        }
        Ok(())
    })
}
release!(silantui_progress_free, Mutex<Task>);
#[unsafe(no_mangle)]
extern "C" fn silantui_progress_groups(p: Progress) -> *mut ProgressGroups {
    owned(|| {
        lock(p)?
            .state
            .groups
            .clone()
            .ok_or_else(|| "No progress groups".into())
    })
}
#[repr(C)]
struct Snapshot {
    completed: u64,
    total: u64,
    transient: i32,
    grouped: i32,
}
#[unsafe(no_mangle)]
extern "C" fn silantui_progress_state(p: Progress, out: Option<&mut Snapshot>) -> i32 {
    call(|| {
        let t = lock(p)?;
        *out.ok_or("Missing snapshot output")? = Snapshot {
            completed: t.state.completed,
            total: t.state.total,
            transient: t.state.transient.into(),
            grouped: t.state.groups.is_some().into(),
        };
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_progress_description(p: Progress) -> Str {
    string(|| Ok(lock(p)?.state.description.clone()))
}
macro_rules! action {
    ($name:ident,$method:ident) => {
        #[unsafe(no_mangle)]
        extern "C" fn $name(p: Progress) -> i32 {
            call(|| Ok(lock(p)?.$method()?))
        }
    };
}
action!(silantui_progress_start, start);
action!(silantui_progress_stop, stop);
action!(silantui_progress_refresh, refresh);
action!(silantui_progress_checkpoint, checkpoint);
#[unsafe(no_mangle)]
extern "C" fn silantui_advance(p: Progress, advance: u64) -> i32 {
    silantui_update(p, None, advance, None, std::ptr::null(), 1)
}
#[unsafe(no_mangle)]
extern "C" fn silantui_update(
    p: Progress,
    completed: Option<&u64>,
    advance: u64,
    total: Option<&u64>,
    description: Str,
    refresh: i32,
) -> i32 {
    call(|| {
        Ok(lock(p)?.update(
            completed.copied(),
            advance,
            total.copied(),
            optional(description)?,
            refresh != 0,
        )?)
    })
}
