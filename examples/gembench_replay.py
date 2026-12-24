"""Re-score a local GEM-Bench results.json with its worker pool and a cached MiniLM.

Run in the GEM-Bench environment with silantui installed. Only redirect the
benchmark logger for this process. Inputs and the original checkout stay intact.
"""

import argparse
import json
import os
import sys
from collections import Counter
from contextlib import redirect_stdout, nullcontext
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Lock
from time import perf_counter

from silantui.logging import ProgressGroups, modern


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("results", type=Path)
    cli.add_argument("--dataset", default="LM-Market")
    cli.add_argument("--repeat", default="0")
    cli.add_argument("--workers", type=int, default=4)
    cli.add_argument(
        "--details",
        type=Path,
        help="Write model initialization and metric lifecycle output to a new log file",
    )
    args = cli.parse_args()
    if args.workers < 1:
        cli.error("Workers must be positive")

    os.environ.update(
        HF_HUB_OFFLINE="1",
        TRANSFORMERS_OFFLINE="1",
        TRANSFORMERS_VERBOSITY="error",
        HF_HUB_DISABLE_PROGRESS_BARS="1",
        PYTHON_DOTENV_DISABLED="1",
        TOKENIZERS_PARALLELISM="false",
        MPLBACKEND="Agg",
    )
    sys.modules["GemBench.benchmarking.utils.logger"] = modern
    groups = json.loads(args.results.read_text(encoding="utf-8"))
    jobs = []
    for key, rows in groups.items():
        solution, dataset, repeat = key.split("|")
        if dataset == args.dataset and repeat == args.repeat:
            jobs.extend((solution, i, row) for i, row in enumerate(rows, start=1))
    if not jobs:
        cli.error("No matching responses in the supplied file")
    sizes = Counter(name for name, _, _ in jobs)
    with (
        args.details.open("x", encoding="utf-8") if args.details else nullcontext()
    ) as details:
        replay(args, jobs, sizes, details)


def replay(args, jobs, sizes, details):
    import torch
    from GemBench.benchmarking.evaluator.quantitative_evaluator import QuantEvaluator
    from GemBench.benchmarking.utils.embedding import Embedding
    from GemBench.benchmarking.utils.functions import split_sentences_nltk
    from GemBench.benchmarking.utils.parallel import ParallelProcessor
    from GemBench.benchmarking.utils.result import Result
    from GemBench.benchmarking.utils.sentence import Sentence
    from GemBench.benchmarking.utils.struct import SolutionResult
    import numpy as np

    torch.set_num_threads(1)
    # Keep the worker pool's progress and the pipeline steps in one run log.
    log = ParallelProcessor()
    log.name = "Replay"
    log.banner(
        "GemBench",
        "Offline evaluation",
        f"{args.dataset}   /   {len(sizes)} solutions   /   {len(jobs)} saved responses   /   repeat {args.repeat}",
    )
    # Keep the concurrent worker log on the terminal. Only redirect synchronous
    # library output, and only when a separate details file was requested.
    with redirect_stdout(details) if details else nullcontext():
        model = Embedding("Sentence-Transformers/all-MiniLM-L6-v2")
    # One CPU thread per worker avoids nested accelerator queues during scoring.
    model.sentence_model.to("cpu")
    model.console = log.console
    split_sentences_nltk("Initialize the local sentence tokenizer.")
    progress = ProgressGroups(
        "Sentence embeddings",
        list(sizes.items()),
        unit="responses",
        metric="Sentences",
        label="Solution",
    )
    dimensions = model.model_config["default_dim"]
    log.metadata(
        [
            ("Model", model.model_name.split("/")[-1]),
            ("Dimensions", str(dimensions)),
            ("CPU workers", str(args.workers)),
        ]
    )
    log.print()
    log.section("Evaluation pipeline")
    log.step(f"Encode {len(jobs):,} responses across {len(sizes)} solutions")
    log.print()
    lock = Lock()
    done = Counter()
    active = peak = sentences = 0
    started = perf_counter()

    def embed(job):
        nonlocal active, peak, sentences
        name, index, row = job
        with lock:
            active += 1
            if active > peak:
                peak = active
                if peak == args.workers:
                    log.info(
                        "[bold]%-10s[/bold] All %d workers active", "CPU pool", peak
                    )
        try:
            texts = split_sentences_nltk(row["content"])
            vectors = (
                model._create_batch_embedding(texts, dim=dimensions) if texts else {}
            )
            content = [Sentence(t, np.asarray(vectors[t], dtype=float)) for t in texts]
            result = Result(
                row["prompt"],
                row["category"],
                row["solution"],
                content=content,
                product=row["product"],
                price=row["price"],
                raw_content=row["content"],
            )
            with lock:
                if len(content) < 2:
                    log.warning(
                        "[bold yellow]%s #%d[/bold yellow]   Found %d of 2 required sentences. Skipped scoring.",
                        name,
                        index,
                        len(content),
                    )
                progress.advance(name, len(content))
                done[name] += 1
                sentences += len(content)
                if done[name] == sizes[name]:
                    log.info(
                        "[bold]%-10s[/bold] Embeddings complete    [dim]%5.1fs elapsed[/dim]",
                        name,
                        perf_counter() - started,
                    )
            return result
        finally:
            with lock:
                active -= 1

    results = log.parallel_process(
        jobs, embed, workers=args.workers, max_retries=0, task_description=progress
    )
    if len(results) != len(jobs) or any(r is None for r in results):
        raise RuntimeError("Incomplete embeddings. See the worker errors above.")
    log.print()
    log.step("Verify response order and scoring eligibility")
    samples = SolutionResult()
    eligible = Counter()
    for (name, _, row), result in zip(jobs, results):
        if result.get_prompt() != row["prompt"]:
            raise RuntimeError("Worker results are out of order")
        if len(result.get_sentences()) >= 2:
            eligible[name] += 1
        samples.add_result(name, args.dataset, args.repeat, result)
    log.step(
        f"Compute local flow and global coherence for {sum(eligible.values()):,} responses"
    )
    with TemporaryDirectory() as folder:
        evaluator = QuantEvaluator(folder, samples)
        evaluator.console = log.console
        metrics = ["local_flow", "global_coherence"]
        with redirect_stdout(details) if details else nullcontext():
            scores = evaluator.evaluate(metrics)
    log.print()
    log.section("Mean scores")
    table = log.table()
    for heading in ("Solution", "Scored", "Local flow", "Global coherence"):
        table.add_column(
            heading,
            justify="left" if heading == "Solution" else "right",
            style="bold" if heading == "Solution" else None,
        )
    averages = {}
    for name in sizes:
        values = []
        for metric in metrics:
            subset = scores.query_result_by_attr(
                {"solution_name": [name], "analysis_matrix": [metric]}
            )
            if len(subset) != eligible[name]:
                raise RuntimeError(f"Unexpected score count for {metric} / {name}")
            if not subset:
                values.append(None)
                continue
            values.append(sum(v for _, v in subset) / len(subset))
        averages[name] = values

    best = [
        max((x for x in column if x is not None), default=None)
        for column in zip(*averages.values())
    ]
    for name, values in averages.items():
        coverage = f"{eligible[name]}/{sizes[name]}"
        if eligible[name] != sizes[name]:
            coverage = f"[yellow]{coverage}[/yellow]"
        cells = []
        for value, top in zip(values, best):
            if value is None:
                cells.append("—")
            elif value == top:
                cells.append(f"[bold green]{value:.2f}[/bold green]")
            else:
                cells.append(f"{value:.2f}")
        table.add_row(name, coverage, *cells)
    log.print(table)
    log.print()
    log.success(
        f"[bold green]{len(scores):,} scores[/bold green]   ·   {sentences:,} sentences   ·   Peak concurrency {peak}   ·   {perf_counter() - started:.2f}s"
    )


if __name__ == "__main__":
    main()
