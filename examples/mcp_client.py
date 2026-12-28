"""Call the configured model with the optional Python MCP SDK (mcp 2.x)."""

import asyncio
import os
from time import monotonic

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

from silantui import ModernLogger


async def main():
    log = ModernLogger("review", persist=False)
    log.chapter("Dataset review")
    log.metrics({"Server": "silantui", "Transport": "stdio", "Tool": "ask"})
    args = ["mcp"]
    if directory := os.getenv("SILANTUI_HOME"):
        args.extend(["--config-dir", directory])
    server = StdioServerParameters(command="silantui", args=args)
    async with stdio_client(server) as (reader, writer), ClientSession(
        reader, writer
    ) as client:
        with log.action("Discover the model tool", next_step="Check the class balance"):
            await client.initialize()
            tools = await client.list_tools()
            if not any(tool.name == "ask" for tool in tools.tools):
                raise RuntimeError("The server did not advertise ask")

        report = "Class A has 96 samples. Class B has 32 samples."
        log.label("Input", report, style="info")
        with log.action("Check the class balance"):
            started = monotonic()
            preview = ""
            with log.stream("Model reply", min_interval_s=0.05) as view:

                async def progress(_step, _total, message):
                    nonlocal preview
                    if message:
                        preview += message
                        view.update_text(preview, monotonic() - started)

                result = await client.call_tool(
                    "ask",
                    {
                        "prompt": f"Explain the imbalance and suggest a next step. {report}",
                        "stream": True,
                    },
                    progress_callback=progress,
                )
                if result.is_error:
                    raise RuntimeError("Model review failed")
                answer = result.content[0].text
                view.update_text(answer, monotonic() - started)
        log.label("Complete", "Final response received", style="success")


if __name__ == "__main__":
    asyncio.run(main())
