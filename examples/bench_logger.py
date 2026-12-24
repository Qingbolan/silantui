"""Measure four-group progress bookkeeping and output volume on a local sink."""

import statistics
import time

from silantui import ModernLogger
from silantui.logging import ProgressGroups
from silantui.terminal import Console


class Sink:
    def __init__(self):
        self.writes = 0
        self.bytes = 0

    def write(self, text):
        self.writes += 1
        self.bytes += len(text.encode("utf-8"))
        return len(text)

    def flush(self):
        pass


def measure(terminal):
    sink = Sink()
    log = ModernLogger(persist=False)
    log.console = Console(file=sink, force_terminal=terminal, width=94, height=38)
    groups = ProgressGroups("Embedding", [(name, 2500) for name in "ABCD"])
    progress, task = log.progress(10000, groups)
    start = time.perf_counter()
    with progress:
        for index in range(10000):
            groups.advance("ABCD"[index % 4], 20)
            progress.advance(task)
    elapsed_ms = (time.perf_counter() - start) * 1000
    assert progress.tasks[task].completed == 10000
    assert all(done == 2500 for _, done, _ in groups.counts)
    return elapsed_ms, sink.writes, sink.bytes


if __name__ == "__main__":
    for mode, terminal in [("Pipe", False), ("Terminal", True)]:
        samples = [measure(terminal) for _ in range(11)]
        ms, writes, size = map(statistics.median, zip(*samples))
        print(f"{mode}   10,000 updates   {ms:.2f} ms   {writes} writes   {size} bytes")
