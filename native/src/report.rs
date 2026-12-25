use super::*;
use output::Stream;
use silantui::{Column, LogTable, StreamView, Surface};

#[repr(C)]
pub(super) struct Field {
    key: Str,
    value: Str,
}
pub(super) fn fields(p: *const Field, n: usize) -> Result<Vec<(String, String)>> {
    array(p, n)?
        .iter()
        .map(|f| Ok((text(f.key)?.into(), text(f.value)?.into())))
        .collect()
}
#[unsafe(no_mangle)]
extern "C" fn silantui_metadata(p: Logger, items: *const Field, n: usize) -> i32 {
    call(|| {
        let values = fields(items, n)?;
        Ok(get(p)?.render(|l| l.metadata(&values))?)
    })
}
type Table<'a> = Option<&'a Mutex<LogTable>>;
#[unsafe(no_mangle)]
extern "C" fn silantui_table(title: Str) -> *mut Mutex<LogTable> {
    owned(|| Ok(Mutex::new(LogTable::report(optional(title)?.unwrap_or("")))))
}
release!(silantui_table_free, Mutex<LogTable>);
#[unsafe(no_mangle)]
extern "C" fn silantui_add_column(
    p: Table,
    header: Str,
    style: Str,
    width: usize,
    justify: Str,
) -> i32 {
    call(|| {
        let column = Column {
            name: text(header)?.into(),
            style: optional(style)?.unwrap_or_default().into(),
            width: (width != 0).then_some(width),
            justify: optional(justify)?.unwrap_or_default().into(),
        };
        lock(p)?.columns.push(column);
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_add_row(p: Table, values: *const Str, n: usize, style: Str) -> i32 {
    call(|| {
        let s = Surface {
            width: 80,
            color: true,
        };
        let style = optional(style)?.unwrap_or_default();
        let row = array(values, n)?
            .iter()
            .map(|v| Ok(s.paint(&s.markup(text(*v)?), style)))
            .collect::<Result<_>>()?;
        let mut t = lock(p)?;
        while t.columns.len() < n {
            t.columns.push(Column::default())
        }
        t.rows.push(row);
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_print_table(p: Logger, table: Table) -> i32 {
    call(|| {
        let table = lock(table)?;
        Ok(get(p)?.render(|l| l.print_table(&table))?)
    })
}
#[repr(C)]
struct StreamOptions {
    title: Str,
    width: usize,
    min_interval_s: f64,
    tags: *const Str,
    tag_count: usize,
    inside: *const Str,
    inside_count: usize,
    gray: Str,
    styles: *const Field,
    style_count: usize,
}
#[unsafe(no_mangle)]
extern "C" fn silantui_stream_defaults() -> StreamOptions {
    StreamOptions {
        title: c"Streaming".as_ptr(),
        width: 0,
        min_interval_s: 0.25,
        tags: std::ptr::null(),
        tag_count: 0,
        inside: std::ptr::null(),
        inside_count: 0,
        gray: c"grey62".as_ptr(),
        styles: std::ptr::null(),
        style_count: 0,
    }
}
#[unsafe(no_mangle)]
extern "C" fn silantui_stream(p: Logger, opts: Option<&StreamOptions>) -> *mut Mutex<Stream> {
    owned(|| {
        let defaults = silantui_stream_defaults();
        let o = opts.unwrap_or(&defaults);
        let strings = |items, n| {
            array(items, n)?
                .iter()
                .map(|v| Ok(text(*v)?.to_owned()))
                .collect::<Result<Vec<_>>>()
        };
        let tags = if o.tags.is_null() {
            vec!["product".to_owned()]
        } else {
            strings(o.tags, o.tag_count)?
        };
        let inside = if o.inside.is_null() {
            tags.clone()
        } else {
            strings(o.inside, o.inside_count)?
        };
        let view = StreamView {
            title: text(o.title)?.into(),
            inside,
            tags,
            gray: text(o.gray)?.into(),
            styles: fields(o.styles, o.style_count)?.into_iter().collect(),
        };
        Ok(Mutex::new(Stream::new(
            get(p)?,
            view,
            o.width,
            o.min_interval_s,
        )?))
    })
}
#[unsafe(no_mangle)]
extern "C" fn silantui_update_text(p: Option<&Mutex<Stream>>, value: Str, elapsed: f64) -> i32 {
    call(|| Ok(lock(p)?.update(text(value)?, elapsed)?))
}
#[unsafe(no_mangle)]
extern "C" fn silantui_stream_stop(p: Option<&Mutex<Stream>>) -> i32 {
    call(|| Ok(lock(p)?.stop()?))
}
release!(silantui_stream_free, Mutex<Stream>);
