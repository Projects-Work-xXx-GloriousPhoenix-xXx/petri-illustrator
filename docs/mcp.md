# AI assistants (MCP)

The open window serves the [Model Context Protocol](https://modelcontextprotocol.io), so Claude or
another MCP client can work on the net you see: read it, edit it in batches (places,
transitions, arcs, Petri objects, shared places, layout), make, rename and remove templates, place instances, keep templates in the library, import and export its files,
check it, run simulations (to a time or until a condition comes true) and read their statistics, compare values of parameters in a series of runs and look for the best ones, measure how long tokens take between two places, build the reachability tree, make objects of the repeats in a plain net, get the Rust code of an object, look at a picture of it, open and save
files, export pictures. Every change shows at once and is one step of *Undo*. Many calls can go as one:
`run_script` runs a short [Rhai](https://rhai.rs) script that calls the tools, returns only
what it picks, and is one step of *Undo*, all or nothing. The same rules hold as in the window: arcs only within an object, and a Petri object made only of a finished net.

MCP is on for as long as the program is open, unless turned off in the *MCP* menu; a client set up once connects by itself when
you use it, and opens the program if it is closed. The *MCP* menu in the menu bar says whether the window serves MCP and copies the command for
Claude Code or the entry for Claude Desktop; *MCP → Connect an AI assistant* shows what to add
to the client, with this program's path.
For Claude Desktop, in `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "petri-illustrator": {
      "command": "C:\\path\\to\\petri-illustrator.exe",
      "args": ["--mcp-stdio"]
    }
  }
}
```

For Claude Code: `claude mcp add petri-illustrator -- "C:\path\to\petri-illustrator.exe" --mcp-stdio`.

The client starts the program with `--mcp-stdio`: a bridge with no window that passes messages
to the window's server at `http://127.0.0.1:8766/mcp`. Starting the client opens nothing; a tool
the assistant uses opens the window if none is running, minimized and without taking the focus. A
window already open is used whatever build it is. Working on the editor itself, point the client at
`target\release\petri-illustrator.exe` and renew that copy with `just install`. Clients that speak HTTP can use that address directly. Only programs on
this computer can connect.

The *MCP* menu has a switch, *Serve AI assistants*, and the *Port* (from 1024 to 65535). Both take
effect at once and are remembered, in `mcp.json` in the program's folder of settings, which the
bridge reads for each message: a client set up with `--mcp-stdio` follows a new port by itself,
and with MCP off it opens no window and tells the assistant so. A client given the address needs
the new one. A port that is taken is refused, and the server goes on at the old one. The
`PETRI_ILLUSTRATOR_MCP_PORT` environment variable sets the port for one start, whatever is chosen
in the menu: MCP is then on, and changes in that window are not remembered.
