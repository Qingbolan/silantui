#pragma once
#include "silantui.h"
#include <exception>
#include <initializer_list>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

namespace silantui {
namespace detail {
inline void check(int32_t status) {
  if (status)
    throw std::runtime_error(silantui_last_error());
}
template <class T> T *require(T *p) {
  if (!p)
    throw std::runtime_error(silantui_last_error());
  return p;
}
inline std::vector<const char *> labels(const std::vector<std::string> &choices) {
  std::vector<const char *> names;
  for (const auto &choice : choices)
    names.push_back(choice.c_str());
  return names;
}
inline size_t index(const std::vector<std::string> &choices, const std::string &name) {
  for (size_t i = 0; i < choices.size(); ++i)
    if (choices[i] == name)
      return i;
  throw std::invalid_argument("Default is not a choice");
}
inline size_t count(size_t n) {
  if (n == SIZE_MAX)
    throw std::runtime_error(silantui_last_error());
  return n;
}
template <class T, void (*Free)(T *)> class Handle {
  struct Deleter {
    void operator()(T *p) const noexcept { Free(p); }
  };
  std::unique_ptr<T, Deleter> ptr;

protected:
  explicit Handle(T *raw) : ptr(require(raw)) {}

public:
  T *get() const noexcept { return ptr.get(); }
};
} // namespace detail
using Options = silantui_options;
using StreamOptions = silantui_stream_options;
inline Options defaults() { return silantui_defaults(); }
inline StreamOptions stream_defaults() { return silantui_stream_defaults(); }
inline std::string version() { return silantui_version(); }

class LLM : public detail::Handle<silantui_llm, silantui_llm_free> {
public:
  explicit LLM(const char *profile = nullptr, const char *model = nullptr)
      : Handle(silantui_llm_load(profile, model)) {}
  std::string submit(const std::string &prompt, const char *model = nullptr) const {
    return detail::require(silantui_llm_submit(get(), prompt.c_str(), model));
  }
  std::string operator()(const std::string &prompt, const char *model = nullptr) const {
    return submit(prompt, model);
  }
};

class ProgressGroups : public detail::Handle<silantui_groups, silantui_groups_free> {
  friend class Progress;
  explicit ProgressGroups(silantui_groups *raw) : Handle(raw) {}

public:
  ProgressGroups(const std::string &title, std::initializer_list<silantui_group> groups,
                 const char *unit = "items", const char *metric = "Count",
                 const char *label = "Group")
      : Handle(silantui_groups_new(title.c_str(), groups.begin(), groups.size(), unit, metric,
                                   label)) {}
  ProgressGroups(const std::string &title, const std::vector<silantui_group> &groups,
                 const char *unit = "items", const char *metric = "Count",
                 const char *label = "Group")
      : Handle(silantui_groups_new(title.c_str(), groups.data(), groups.size(), unit, metric,
                                   label)) {}
  void advance(const std::string &name, uint64_t value = 1) const {
    detail::check(silantui_groups_advance(get(), name.c_str(), value));
  }
  std::vector<std::tuple<std::string, uint64_t, uint64_t>> counts() const {
    std::vector<std::tuple<std::string, uint64_t, uint64_t>> rows;
    const auto n = detail::count(silantui_groups_size(get()));
    for (size_t i = 0; i < n; ++i) {
      uint64_t done, metric;
      auto name = detail::require(silantui_groups_count(get(), i, &done, &metric));
      rows.emplace_back(name, done, metric);
    }
    return rows;
  }
};

class Progress : public detail::Handle<silantui_task, silantui_progress_free> {
  friend class ModernLogger;
  explicit Progress(silantui_task *raw) : Handle(raw) { start(); }

public:
  void start() const { detail::check(silantui_progress_start(get())); }
  void stop() const { detail::check(silantui_progress_stop(get())); }
  void refresh() const { detail::check(silantui_progress_refresh(get())); }
  void checkpoint() const { detail::check(silantui_progress_checkpoint(get())); }
  void advance(uint64_t n = 1) const { detail::check(silantui_advance(get(), n)); }
  void update(std::optional<uint64_t> completed = {}, uint64_t advance = 0,
              std::optional<uint64_t> total = {}, const char *description = nullptr,
              bool refresh = true) const {
    detail::check(silantui_update(get(), completed ? &*completed : nullptr, advance,
                                  total ? &*total : nullptr, description, refresh));
  }
  silantui_snapshot state() const {
    silantui_snapshot s{};
    detail::check(silantui_progress_state(get(), &s));
    return s;
  }
  uint64_t completed() const { return state().completed; }
  uint64_t total() const { return state().total; }
  bool finished() const {
    auto s = state();
    return s.completed >= s.total;
  }
  bool transient() const { return state().transient != 0; }
  std::string description() const { return detail::require(silantui_progress_description(get())); }
  std::optional<ProgressGroups> groups() const {
    if (!state().grouped)
      return std::nullopt;
    return ProgressGroups(silantui_progress_groups(get()));
  }
};

class Table : public detail::Handle<silantui_report, silantui_table_free> {
public:
  explicit Table(const std::string &title = "") : Handle(silantui_table(title.c_str())) {}
  void add_column(const std::string &header = "", const char *style = nullptr, size_t width = 0,
                  const char *justify = nullptr) {
    detail::check(silantui_add_column(get(), header.c_str(), style, width, justify));
  }
  void add_row(std::initializer_list<const char *> values, const char *style = nullptr) {
    detail::check(silantui_add_row(get(), values.begin(), values.size(), style));
  }
  template <class... Cells> void add_row(const std::string &first, const Cells &...rest) {
    add_row({first.c_str(), std::string(rest).c_str()...});
  }
};
class Stream : public detail::Handle<silantui_text_stream, silantui_stream_free> {
  friend class ModernLogger;
  explicit Stream(silantui_text_stream *raw) : Handle(raw) {}

public:
  void update_text(const std::string &text, double elapsed_s) const {
    detail::check(silantui_update_text(get(), text.c_str(), elapsed_s));
  }
  void stop() const { detail::check(silantui_stream_stop(get())); }
};

class Experiment : public detail::Handle<silantui_experiment, silantui_experiment_free> {
  friend class ModernLogger;
  explicit Experiment(silantui_experiment *raw) : Handle(raw) {}

public:
  void style(const std::string &label, const std::string &style) const {
    detail::check(silantui_experiment_style(get(), label.c_str(), style.c_str()));
  }
  void metrics(std::initializer_list<silantui_metric> fields) const {
    detail::check(silantui_experiment_metrics(get(), fields.begin(), fields.size()));
  }
  void round(const std::string &name, uint64_t correct, uint64_t total,
             std::initializer_list<silantui_field> fields = {}) const {
    detail::check(silantui_experiment_round(get(), name.c_str(), correct, total, fields.begin(),
                                           fields.size()));
  }
  void details(const std::string &title, const std::vector<std::string> &columns,
               const std::vector<std::vector<std::string>> &rows, size_t preview = 5) const {
    std::vector<const char *> names, cells;
    for (const auto &column : columns)
      names.push_back(column.c_str());
    for (const auto &row : rows) {
      if (row.size() != columns.size())
        throw std::invalid_argument("Each detail row must match the column list");
      for (const auto &value : row)
        cells.push_back(value.c_str());
    }
    detail::check(silantui_experiment_details(get(), title.c_str(), names.data(), names.size(),
                                             cells.data(), rows.size(), preview));
  }
  void expand(bool expanded) const {
    detail::check(silantui_experiment_expand(get(), expanded));
  }
  void toggle() const { detail::check(silantui_experiment_toggle(get())); }
  void page(int32_t delta) const { detail::check(silantui_experiment_page(get(), delta)); }
  void record(const std::string &text) const {
    detail::check(silantui_experiment_record(get(), text.c_str()));
  }
  void refresh() const { detail::check(silantui_experiment_refresh(get())); }
  void stop() const { detail::check(silantui_experiment_stop(get())); }
};

class ModernLogger : public detail::Handle<silantui_logger, silantui_logger_free> {
  explicit ModernLogger(silantui_logger *raw) : Handle(raw) {}
  static silantui_logger *create(const std::string &name, Options o) {
    o.name = name.c_str();
    return silantui_logger_new(&o);
  }

public:
  explicit ModernLogger(Options options = defaults()) : Handle(silantui_logger_new(&options)) {}
  explicit ModernLogger(const std::string &name, Options options = defaults())
      : Handle(create(name, options)) {}
  static ModernLogger resume(const std::string &path, Options options = defaults()) {
    return ModernLogger(silantui_resume(path.c_str(), &options));
  }
  std::string name() const { return detail::require(silantui_name(get())); }
  void set_name(const std::string &name) { detail::check(silantui_set_name(get(), name.c_str())); }
  std::string log_path() const { return detail::require(silantui_log_path(get())); }
  std::string current_chapter() const { return detail::require(silantui_current_chapter(get())); }
  std::string current_subsection() const { return detail::require(silantui_current_subsection(get())); }
  std::string heading_number() const { return detail::require(silantui_heading_number(get())); }
  std::string current_section() const { return detail::require(silantui_current_section(get())); }
  size_t step_number() const { return detail::count(silantui_step_number(get())); }
  void print(const std::string &message) const {
    detail::check(silantui_print(get(), message.c_str()));
  }
  void debug(const std::string &message) const {
    detail::check(silantui_debug(get(), message.c_str()));
  }
  void info(const std::string &message) const {
    detail::check(silantui_info(get(), message.c_str()));
  }
  void warning(const std::string &message) const {
    detail::check(silantui_warning(get(), message.c_str()));
  }
  void error(const std::string &message) const {
    detail::check(silantui_error(get(), message.c_str()));
  }
  void critical(const std::string &message) const {
    detail::check(silantui_critical(get(), message.c_str()));
  }
  void exception(const std::string &message) const {
    detail::check(silantui_exception(get(), message.c_str()));
  }
  void highlight(const std::string &message) const {
    detail::check(silantui_highlight(get(), message.c_str()));
  }
  void success(const std::string &message) const {
    detail::check(silantui_success(get(), message.c_str()));
  }
  void stage(const std::string &message) const {
    detail::check(silantui_stage(get(), message.c_str()));
  }
  bool confirm(const std::string &question, std::optional<bool> initial = std::nullopt,
               const std::string &hint = "") const {
    const auto result = silantui_confirm(get(), question.c_str(), initial ? int(*initial) : -1,
                                          hint.c_str());
    if (result < 0)
      detail::check(result);
    return result == 1;
  }
  std::string ask(const std::string &question, std::optional<std::string> initial = std::nullopt,
                  const std::string &hint = "") const {
    return detail::require(silantui_ask(get(), question.c_str(),
                                         initial ? initial->c_str() : nullptr, hint.c_str()));
  }
  std::string select(const std::string &question, const std::vector<std::string> &choices,
                     const std::optional<std::string> &initial = std::nullopt,
                     const std::string &hint = "") const {
    const auto labels = detail::labels(choices);
    const size_t index = initial ? detail::index(choices, *initial) : SIZE_MAX;
    return choices.at(detail::count(silantui_select(get(), question.c_str(), labels.data(),
                                                     labels.size(), index, hint.c_str())));
  }
  std::vector<std::string> multiselect(
      const std::string &question, const std::vector<std::string> &choices,
      const std::optional<std::vector<std::string>> &initial = std::nullopt,
      size_t minimum = 1, size_t maximum = SIZE_MAX, const std::string &hint = "") const {
    const auto labels = detail::labels(choices);
    std::vector<size_t> defaults, out(labels.size());
    if (initial)
      for (const auto &name : *initial)
        defaults.push_back(detail::index(choices, name));
    const size_t empty = 0;
    const auto *values = initial && defaults.empty() ? &empty : defaults.data();
    const auto count = detail::count(silantui_multiselect(
        get(), question.c_str(), labels.data(), labels.size(), initial ? values : nullptr,
        defaults.size(), minimum, maximum, hint.c_str(), out.data()));
    std::vector<std::string> result;
    for (size_t i = 0; i < count; ++i)
      result.push_back(choices.at(out[i]));
    return result;
  }
  void chapter(const std::string &message) const {
    detail::check(silantui_chapter(get(), message.c_str()));
  }
  void subsection(const std::string &message) const {
    detail::check(silantui_subsection(get(), message.c_str()));
  }
  void section(const std::string &message) const {
    detail::check(silantui_section(get(), message.c_str()));
  }
  template <class Work>
  void action(const std::string &message, Work &&work,
              const std::optional<std::string> &next = std::nullopt) const {
    detail::check(silantui_begin_step(get(), message.c_str(), next ? next->c_str() : nullptr));
    try {
      std::forward<Work>(work)();
    } catch (...) {
      silantui_end_step(get(), 0);
      throw;
    }
    detail::check(silantui_end_step(get(), 1));
  }
  void step(const std::string &message) const {
    detail::check(silantui_step(get(), message.c_str()));
  }
  void error_box(const std::string &message) const {
    detail::check(silantui_error_box(get(), message.c_str()));
  }
  void gradient_text(const std::string &message) const {
    detail::check(silantui_gradient_text(get(), message.c_str()));
  }
  void exception(const std::exception &e) const { exception(e.what()); }
  void banner(const std::string &project, const std::string &title, const std::string &description,
              const char *font = "slant") const {
    detail::check(
        silantui_banner(get(), project.c_str(), title.c_str(), description.c_str(), font));
  }
  void info_panel(const std::string &title, const std::string &message) const {
    detail::check(silantui_info_panel(get(), title.c_str(), message.c_str()));
  }
  void metadata(std::initializer_list<silantui_field> fields) const {
    detail::check(silantui_metadata(get(), fields.begin(), fields.size()));
  }
  void file_saved(const std::string &path, const char *name = nullptr) const {
    detail::check(silantui_file_saved(get(), path.c_str(), name));
  }
  void label(const std::string &label, const std::string &message,
             const char *style = nullptr) const {
    detail::check(silantui_label(get(), label.c_str(), message.c_str(), style));
  }
  void metrics(std::initializer_list<silantui_metric> fields) const {
    detail::check(silantui_metrics(get(), fields.begin(), fields.size()));
  }
  Experiment experiment(const std::string &title = "Experiment", bool interactive = false) const {
    return Experiment(silantui_experiment_new(get(), title.c_str(), interactive));
  }
  Table table(const std::string &title = "") const { return Table(title); }
  void print(const Table &t) const { detail::check(silantui_print_table(get(), t.get())); }
  Progress progress(uint64_t total = 100, const std::string &description = "Processing") const {
    return Progress(silantui_progress(get(), total, description.c_str()));
  }
  Progress progress(uint64_t total, const ProgressGroups &groups) const {
    return Progress(silantui_group_progress(get(), total, groups.get()));
  }
  Progress tmp_progress(uint64_t total = 100, const std::string &description = "Processing") const {
    return Progress(silantui_tmp_progress(get(), total, description.c_str()));
  }
  Progress progress_bar(uint64_t total, const std::string &description = "Processing",
                        bool transient = false) const {
    return Progress(silantui_progress_bar(get(), total, description.c_str(), transient));
  }
  std::optional<Progress> resume_progress() const {
    silantui_task *p = nullptr;
    detail::check(silantui_resume_progress(get(), &p));
    if (!p)
      return std::nullopt;
    return Progress(p);
  }
  Stream stream(const StreamOptions &options) const {
    return Stream(silantui_stream(get(), &options));
  }
  Stream stream(const std::string &title = "Streaming", size_t width = 0,
                double min_interval_s = 0.25) const {
    auto o = stream_defaults();
    o.title = title.c_str();
    o.width = width;
    o.min_interval_s = min_interval_s;
    return stream(o);
  }
};
} // namespace silantui
