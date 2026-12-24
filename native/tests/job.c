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
  CHECK(strcmp(silantui_version(), argv[2]) == 0);
  CHECK(silantui_step(NULL, "invalid") < 0 && *silantui_last_error());
  silantui_options o = silantui_defaults();
  o.log_file = argv[1];
  silantui_logger *log = silantui_logger_new(&o);
  CHECK(log);
  CHECK(silantui_info(log, "\xff") < 0);
  OK(silantui_set_name(log, "evaluation"));
  OK(silantui_banner(log, "GemBench", "Evaluation", "Offline", NULL));
  silantui_field fields[] = {{"Workers", "2"}, {"Model", "MiniLM"}};
  OK(silantui_metadata(log, fields, 2));
  OK(silantui_section(log, "Evaluation pipeline"));
  OK(silantui_step(log, "Encode"));
  CHECK(silantui_step_number(log) == 1);
  OK(silantui_info(log, "Ready"));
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
