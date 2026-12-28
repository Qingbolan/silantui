#ifndef SILANTUI_H
#define SILANTUI_H
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* UTF-8 C strings and arrays are borrowed for the call. Free each owned handle
 * exactly once after its last call on all threads. All free functions accept NULL.
 * Failure returns -1, NULL or SIZE_MAX. Read last_error on the calling thread.
 * Getter strings last until the next string getter on this thread. Copy them
 * before sharing. Version is static. Errors last until the next failure. */
typedef struct silantui_logger silantui_logger;
typedef struct silantui_task silantui_task;
typedef struct silantui_groups silantui_groups;
typedef struct silantui_report silantui_report;
typedef struct silantui_text_stream silantui_text_stream;

/* NULL profile/model use defaults. submit returns a thread-local getter string.
 * A per-call model never mutates the shared handle. */
typedef struct silantui_llm silantui_llm;
silantui_llm *silantui_llm_load(const char *profile, const char *model);
const char *silantui_llm_submit(const silantui_llm *, const char *prompt, const char *model);
void silantui_llm_free(silantui_llm *);

const char *silantui_last_error(void);
const char *silantui_version(void);
enum silantui_level {
  SILANTUI_DEBUG,
  SILANTUI_INFO,
  SILANTUI_WARNING,
  SILANTUI_ERROR,
  SILANTUI_CRITICAL
};
typedef struct {
  const char *name;
  int32_t level;
  const char *log_file;
  uint64_t max_bytes;
  size_t backup_count;
  int32_t persist, to_stderr;
} silantui_options;
typedef struct {
  const char *key, *value;
} silantui_field;
typedef struct {
  const char *name;
  uint64_t total;
} silantui_group;
typedef struct {
  uint64_t completed, total;
  int32_t transient, grouped;
} silantui_snapshot;

silantui_options silantui_defaults(void);
/* NULL options select defaults, including a private transcript. */
silantui_logger *silantui_logger_new(const silantui_options *options);
silantui_logger *silantui_resume(const char *path, const silantui_options *options);
void silantui_logger_free(silantui_logger *);
const char *silantui_log_path(silantui_logger *);
const char *silantui_name(silantui_logger *);
int32_t silantui_set_name(silantui_logger *, const char *);
const char *silantui_current_chapter(silantui_logger *);
const char *silantui_current_subsection(silantui_logger *);
const char *silantui_heading_number(silantui_logger *);
const char *silantui_current_section(silantui_logger *);
size_t silantui_step_number(silantui_logger *);
/* Synchronous questions. hint may be NULL. With no terminal, only explicit
 * defaults succeed. For confirmation use -1 for absent, 0 for no, 1 for yes.
 * ask returns a borrowed string. select returns a zero-based index.
 * SIZE_MAX means no default for select and no upper limit for multiselect.
 * For multiselect pass NULL,0 for no defaults. out must hold n indices.
 * Returns the selected count or SIZE_MAX. Cancellation is an error. */
int32_t silantui_confirm(silantui_logger *, const char *title, int32_t initial, const char *hint);
const char *silantui_ask(silantui_logger *, const char *title, const char *initial, const char *hint);
size_t silantui_select(silantui_logger *, const char *title, const char *const *labels, size_t n,
                       size_t initial, const char *hint);
size_t silantui_multiselect(silantui_logger *, const char *title, const char *const *labels, size_t n,
                            const size_t *defaults, size_t count, size_t min, size_t max,
                            const char *hint, size_t *out);
int32_t silantui_banner(silantui_logger *, const char *project, const char *title,
                        const char *description, const char *font);
int32_t silantui_metadata(silantui_logger *, const silantui_field *, size_t count);
int32_t silantui_info_panel(silantui_logger *, const char *title, const char *message);
int32_t silantui_file_saved(silantui_logger *, const char *path, const char *name);
int32_t silantui_print(silantui_logger *, const char *message);
int32_t silantui_debug(silantui_logger *, const char *message);
int32_t silantui_info(silantui_logger *, const char *message);
int32_t silantui_warning(silantui_logger *, const char *message);
int32_t silantui_error(silantui_logger *, const char *message);
int32_t silantui_critical(silantui_logger *, const char *message);
int32_t silantui_exception(silantui_logger *, const char *message);
int32_t silantui_highlight(silantui_logger *, const char *message);
int32_t silantui_success(silantui_logger *, const char *message);
int32_t silantui_stage(silantui_logger *, const char *message);
int32_t silantui_chapter(silantui_logger *, const char *message);
int32_t silantui_subsection(silantui_logger *, const char *message);
int32_t silantui_section(silantui_logger *, const char *message);
int32_t silantui_step(silantui_logger *, const char *message);
/* next may be NULL. Close nested views before ending the step. */
int32_t silantui_begin_step(silantui_logger *, const char *message, const char *next);
int32_t silantui_end_step(silantui_logger *, int32_t success);
int32_t silantui_error_box(silantui_logger *, const char *message);
int32_t silantui_gradient_text(silantui_logger *, const char *message);

/* Literal labels and metrics. NULL style selects the theme default.
 * Live experiments start immediately and own one console region until stop/free.
 * interactive != 0 opts into keyboard input on a terminal. */
typedef struct silantui_experiment silantui_experiment;
typedef struct {
  const char *name, *value, *style;
} silantui_metric;
int32_t silantui_label(silantui_logger *, const char *label, const char *message,
                        const char *style);
int32_t silantui_metrics(silantui_logger *, const silantui_metric *, size_t count);
silantui_experiment *silantui_experiment_new(silantui_logger *, const char *title,
                                             int32_t interactive);
int32_t silantui_experiment_style(silantui_experiment *, const char *label, const char *style);
int32_t silantui_experiment_metrics(silantui_experiment *, const silantui_metric *, size_t count);
int32_t silantui_experiment_round(silantui_experiment *, const char *name, uint64_t correct,
                                  uint64_t total, const silantui_field *, size_t count);
/* cells contains row_count * column_count strings in row-major order.
 * The first column contains semantic labels. preview=0 starts without rows. */
int32_t silantui_experiment_details(silantui_experiment *, const char *title,
                                    const char *const *columns, size_t column_count,
                                    const char *const *cells, size_t row_count, size_t preview);
int32_t silantui_experiment_expand(silantui_experiment *, int32_t expanded);
int32_t silantui_experiment_toggle(silantui_experiment *);
int32_t silantui_experiment_page(silantui_experiment *, int32_t delta);
int32_t silantui_experiment_record(silantui_experiment *, const char *text);
int32_t silantui_experiment_refresh(silantui_experiment *);
int32_t silantui_experiment_stop(silantui_experiment *);
void silantui_experiment_free(silantui_experiment *);

silantui_groups *silantui_groups_new(const char *title, const silantui_group *, size_t count,
                                     const char *unit, const char *metric, const char *label);
int32_t silantui_groups_advance(silantui_groups *, const char *name, uint64_t value);
size_t silantui_groups_size(silantui_groups *);
const char *silantui_groups_count(silantui_groups *, size_t index, uint64_t *completed,
                                  uint64_t *metric);
void silantui_groups_free(silantui_groups *);

/* Each task handle identifies one counter. Call start, advance/update, stop.
 * Freeing a running task stops it. Use explicit stop to observe I/O errors. */
silantui_task *silantui_progress(silantui_logger *, uint64_t total, const char *description);
silantui_task *silantui_tmp_progress(silantui_logger *, uint64_t total, const char *description);
silantui_task *silantui_progress_bar(silantui_logger *, uint64_t total, const char *description,
                                     int32_t transient);
silantui_task *silantui_group_progress(silantui_logger *, uint64_t total, silantui_groups *);
/* Success with *out == NULL means no pending task. */
int32_t silantui_resume_progress(silantui_logger *, silantui_task **out);
/* Returns a separately owned handle to the same shared counters. */
silantui_groups *silantui_progress_groups(silantui_task *);
int32_t silantui_progress_state(silantui_task *, silantui_snapshot *out);
const char *silantui_progress_description(silantui_task *);
int32_t silantui_progress_start(silantui_task *);
int32_t silantui_progress_stop(silantui_task *);
int32_t silantui_progress_refresh(silantui_task *);
int32_t silantui_progress_checkpoint(silantui_task *);
int32_t silantui_advance(silantui_task *, uint64_t advance);
/* NULL completed, total or description leaves the corresponding field unchanged. */
int32_t silantui_update(silantui_task *, const uint64_t *completed, uint64_t advance,
                        const uint64_t *total, const char *description, int32_t refresh);
void silantui_progress_free(silantui_task *);

silantui_report *silantui_table(const char *title);
int32_t silantui_add_column(silantui_report *, const char *header, const char *style, size_t width,
                            const char *justify);
int32_t silantui_add_row(silantui_report *, const char *const *values, size_t count,
                         const char *style);
int32_t silantui_print_table(silantui_logger *, silantui_report *);
void silantui_table_free(silantui_report *);

typedef struct {
  const char *title;
  size_t width;
  double min_interval_s;
  const char *const *annotated_tags;
  size_t tag_count;
  const char *const *annotated_inside_tags;
  size_t inside_count;
  const char *xml_gray_style;
  const silantui_field *vue_styles;
  size_t style_count;
} silantui_stream_options;
silantui_stream_options silantui_stream_defaults(void);
silantui_text_stream *silantui_stream(silantui_logger *, const silantui_stream_options *);
int32_t silantui_update_text(silantui_text_stream *, const char *full_text, double elapsed_s);
int32_t silantui_stream_stop(silantui_text_stream *);
void silantui_stream_free(silantui_text_stream *);

#ifdef __cplusplus
}
#endif
#endif
