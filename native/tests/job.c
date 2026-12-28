#include <silantui/silantui.h>
#include <stdio.h>
#include <string.h>
#define CHECK(cond)                                                                                \
  do {                                                                                             \
    if (!(cond)) {                                                                                 \
      fprintf(stderr, "C failed on line %d: %s\n", __LINE__, silantui_last_error());               \
      return 1;                                                                                    \
    }                                                                                              \
  } while (0)
#define OK(expr) CHECK((expr) == 0)

int main(int argc, char **argv) {
  CHECK(argc == 3);
  if (strcmp(argv[2], "llm") == 0) {
    silantui_llm *model = silantui_llm_load("review", NULL);
    CHECK(model);
    const char *reply = silantui_llm_submit(model, "rows", "fast");
    CHECK(reply && strcmp(reply, "ok") == 0);
    silantui_llm_free(model);
    return 0;
  }
  CHECK(silantui_step(NULL, "invalid") < 0 && *silantui_last_error());
  silantui_options o = silantui_defaults();
  o.log_file = argv[1];
  silantui_logger *log = silantui_logger_new(&o);
  CHECK(log);
  const char *choices[] = {"A", "B"};
  size_t initial[] = {1, 0}, picked[2];
  if (strcmp(argv[2], "questions") == 0) {
    CHECK(silantui_confirm(log, "Proceed?", 0, NULL) == 1);
    const char *name = silantui_ask(log, "Trial", NULL, NULL);
    CHECK(name && strcmp(name, "test") == 0);
    CHECK(silantui_select(log, "Partition", choices, 2, SIZE_MAX, NULL) == 1);
    CHECK(silantui_multiselect(log, "Outputs", choices, 2, NULL, 0, 1, 2, NULL, picked) == 1);
    CHECK(picked[0] == 0);
    silantui_logger_free(log);
    return 0;
  }
  CHECK(strcmp(silantui_version(), argv[2]) == 0);
  CHECK(silantui_confirm(log, "Run?", -1, NULL) == -1);
  CHECK(silantui_confirm(log, "Run?", 1, NULL) == 1);
  CHECK(strcmp(silantui_ask(log, "Name", "sample", NULL), "sample") == 0);
  CHECK(silantui_select(log, "Split", choices, 2, 1, NULL) == 1);
  CHECK(silantui_multiselect(log, "Checks", choices, 2, initial, 2, 1, 2, NULL, picked) == 2);
  CHECK(picked[0] == 0 && picked[1] == 1);
  CHECK(silantui_info(log, "\xff") < 0);
  OK(silantui_set_name(log, "evaluation"));
  OK(silantui_banner(log, "GemBench", "Evaluation", "Offline", NULL));
  silantui_field fields[] = {{"Workers", "2"}, {"Model", "MiniLM"}};
  OK(silantui_metadata(log, fields, 2));
  OK(silantui_chapter(log, "Evaluation"));
  CHECK(silantui_subsection(log, "Missing parent") < 0);
  OK(silantui_section(log, "Evaluation pipeline"));
  OK(silantui_subsection(log, "Embeddings"));
  CHECK(strcmp(silantui_current_chapter(log), "Evaluation") == 0);
  CHECK(strcmp(silantui_current_subsection(log), "Embeddings") == 0);
  CHECK(strcmp(silantui_heading_number(log), "1.1.1") == 0);
  CHECK(silantui_end_step(log, 1) < 0);
  OK(silantui_begin_step(log, "Encode", "Score"));
  CHECK(silantui_begin_step(log, "Nested", NULL) < 0);
  CHECK(silantui_step_number(log) == 1);
  OK(silantui_info(log, "Ready"));
  OK(silantui_end_step(log, 1));
  OK(silantui_label(log, "Miss", "A [red]", NULL));
  silantui_metric m[] = {{"Stage", "Learning", "info"}, {"Charts", "10", NULL}};
  OK(silantui_metrics(log, m, 2));
  silantui_experiment *view = silantui_experiment_new(log, "Evaluation", 0);
  CHECK(view && !silantui_experiment_new(log, NULL, 0));
  OK(silantui_experiment_metrics(view, m, 2));
  OK(silantui_experiment_style(view, "Review", "bold blue"));
  CHECK(silantui_experiment_round(view, "R0", 5, 2, NULL, 0) < 0);
  OK(silantui_experiment_round(view, "R0", 0, 3, NULL, 0));
  silantui_field counters[] = {{"Missing", "2"}};
  OK(silantui_experiment_round(view, "R1", 1, 3, counters, 1));
  const char *headers[] = {"Status", "Entity"};
  const char *cells[] = {"Miss", "A", "Review", "B"};
  CHECK(silantui_experiment_details(view, "Issues", headers, 2, cells, SIZE_MAX, 1) < 0);
  OK(silantui_experiment_details(view, "Issues", headers, 2, cells, 2, 1));
  OK(silantui_experiment_record(view, "raw [red] formula"));
  OK(silantui_experiment_expand(view, 1));
  OK(silantui_experiment_page(view, 1));
  OK(silantui_experiment_toggle(view));
  OK(silantui_experiment_refresh(view));
  OK(silantui_experiment_stop(view));
  CHECK(silantui_experiment_toggle(view) < 0);
  silantui_experiment_free(view);
  silantui_group rows[] = {{"A", 2}, {"B", 1}};
  silantui_groups *g = silantui_groups_new("Encode", rows, 2, NULL, "Tokens", NULL);
  CHECK(g && !silantui_group_progress(log, 2, g));
  silantui_task *p = silantui_group_progress(log, 3, g);
  CHECK(p);
  OK(silantui_progress_start(p));
  OK(silantui_groups_advance(g, "A", 4));
  OK(silantui_advance(p, 1));
  OK(silantui_warning(log, "One retry"));
  OK(silantui_groups_advance(g, "B", 5));
  OK(silantui_advance(p, 1));
  OK(silantui_groups_advance(g, "A", 6));
  OK(silantui_advance(p, 1));
  OK(silantui_progress_refresh(p));
  OK(silantui_progress_stop(p));
  silantui_progress_free(p);
  silantui_groups_free(g);
  silantui_report *table = silantui_table("Results");
  OK(silantui_add_column(table, "Name", NULL, 0, NULL));
  OK(silantui_add_column(table, "Score", NULL, 0, NULL));
  const char *row[] = {"MiniLM", "99"};
  OK(silantui_add_row(table, row, 2, NULL));
  OK(silantui_print_table(log, table));
  silantui_table_free(table);
  silantui_text_stream *s = silantui_stream(log, NULL);
  OK(silantui_update_text(s, "<product>OK</product>", 1.5));
  OK(silantui_stream_stop(s));
  silantui_stream_free(s);
  OK(silantui_success(log, "Done"));
  p = silantui_tmp_progress(log, 1, "Temporary");
  OK(silantui_progress_start(p));
  OK(silantui_advance(p, 1));
  silantui_progress_free(p);
  p = silantui_progress_bar(log, 8, "Score", 0);
  OK(silantui_progress_start(p));
  silantui_logger_free(log);
  uint64_t completed = 3;
  OK(silantui_update(p, &completed, 0, NULL, NULL, 1));
  OK(silantui_progress_checkpoint(p));
  silantui_progress_free(p);
  return 0;
}
