#include <iostream>
#include <silantui/silantui.hpp>
#include <thread>
using namespace silantui;
#define CHECK(cond)                                                                                \
  do {                                                                                             \
    if (!(cond)) {                                                                                 \
      std::cerr << "C++ failed on line " << __LINE__ << '\n';                                      \
      return 1;                                                                                    \
    }                                                                                              \
  } while (0)

int main(int argc, char **argv) {
  CHECK(argc == 3);
  if (std::string(argv[2]) == "llm") {
    LLM model("review");
    CHECK(model("rows", "fast") == "ok");
    return 0;
  }
  if (std::string(argv[2]) == "resume") {
    auto log = ModernLogger::resume(argv[1]);
    CHECK(log.current_chapter() == "Evaluation" && log.current_subsection() == "Embeddings");
    CHECK(log.heading_number() == "1.1.1");
    CHECK(log.current_section() == "Evaluation pipeline" && log.step_number() == 1);
    CHECK(log.name() == "evaluation" && !log.log_path().empty());
    auto task = log.resume_progress();
    CHECK(task && task->total() == 8 && task->completed() == 3);
    task->advance(5);
    task->stop();
    CHECK(!log.resume_progress());
    return 0;
  }
  auto opt = defaults();
  opt.log_file = argv[1];
  ModernLogger log("evaluation", opt);
  if (std::string(argv[2]) == "questions") {
    CHECK(log.confirm("Proceed?", false));
    CHECK(log.ask("Trial") == "test");
    CHECK(log.select("Partition", {"A", "B"}) == "B");
    CHECK(log.multiselect("Outputs", {"A", "B"}) == std::vector<std::string>{"A"});
    return 0;
  }
  if (std::string(argv[2]) == "live") {
    ProgressGroups g("Encode", {{"A", 200}, {"B", 200}});
    auto p = log.progress(400, g);
    auto run = [&](const char *name) {
      for (int i = 0; i < 200; ++i) {
        g.advance(name, 5);
        p.advance();
        if (i == 99)
          log.info("Halfway");
      }
    };
    std::thread first(run, "A"), second(run, "B");
    first.join();
    second.join();
    CHECK(p.finished() && std::get<2>(p.groups()->counts().at(0)) == 1000);
    p.refresh();
    std::cout << std::flush;
    std::string line;
    std::getline(std::cin, line);
    return 0;
  }
  CHECK(version() == argv[2]);
  CHECK(!log.confirm("Run?", false));
  CHECK(log.ask("Name", "sample") == "sample");
  CHECK(log.select("Split", {"A", "B"}, "B") == "B");
  const std::vector<std::string> checks = {"A", "B"};
  CHECK(log.multiselect("Checks", checks, checks) == checks);
  log.banner("GemBench", "Evaluation", "Offline");
  log.metadata({{"Workers", "2"}, {"Model", "MiniLM"}});
  log.chapter("Evaluation");
  log.section("Evaluation pipeline");
  log.subsection("Embeddings");
  log.action("Encode", [&] { log.info("Ready"); }, "Score");
  log.label("Miss", "A [red]");
  log.metrics({{"Stage", "Learning", "info"}, {"Charts", "10", nullptr}});
  {
    auto view = log.experiment("Evaluation");
    view.metrics({{"Stage", "Learning", "info"}, {"Charts", "10", nullptr}});
    view.style("Review", "bold blue");
    view.round("R0", 0, 3);
    view.round("R1", 1, 3, {{"Missing", "2"}});
    view.details("Issues", {"Status", "Entity"}, {{"Miss", "A"}, {"Review", "B"}}, 1);
    view.record("raw [red] formula");
    view.expand(true);
    view.page(1);
    view.toggle();
    view.refresh();
  }
  {
    ProgressGroups g("Encode", {{"A", 2}, {"B", 1}}, "items", "Tokens");
    auto p = log.progress(3, g);
    try {
      (void)log.progress();
      return 1;
    } catch (const std::runtime_error &) {
    }
    g.advance("A", 4);
    p.advance();
    log.warning("One retry");
    g.advance("B", 5);
    p.advance();
    g.advance("A", 6);
    p.advance();
    CHECK(p.finished());
  }
  auto t = log.table("Results");
  t.add_column("Name");
  t.add_column("Score");
  t.add_row("MiniLM", "99");
  log.print(t);
  {
    auto stream = log.stream();
    stream.update_text("<product>OK</product>", 1.5);
  }
  log.success("Done");
  {
    auto tmp = log.tmp_progress(1, "Temporary");
    tmp.advance();
  }
  auto task = log.progress_bar(8, "Score");
  task.update(3);
  task.checkpoint();
  return 0;
}
