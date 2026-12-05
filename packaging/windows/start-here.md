# Open Timegrapher for Windows

This folder holds everything in this release, for 64-bit Windows 10 or 11.
Open Timegrapher is a standalone app: there is nothing to install. Extract the
whole folder somewhere you keep, such as `Documents`, and run it from
there. To remove it, delete the folder.

| In this folder | What it is |
|---|---|
| **Open Timegrapher.exe** | The desktop app |
| **Command Line** | `timegrapher.exe`, the command line tool, and `timegrapher-mcp.exe`, the server that lets AI chat apps use it |
| **Claude Desktop** | `Open Timegrapher.mcpb`, the Claude Desktop extension |
| **User Guide** | The manual, as pages that open in your browser |
| **Reference** | Installing, the MCP server and the command line's JSON |
| **LICENSE.txt** | The licence (GPL-3.0) |

## Open the App

1. Double-click **Open Timegrapher.exe**. This build is not signed with a
   Microsoft developer certificate, so Windows says *Windows protected your
   PC*. Click **More info**, then **Run anyway**.
2. If Windows asks whether Open Timegrapher may use the microphone, allow it. If
   no input is found later, open **Settings**, **Privacy & security**,
   **Microphone**, and turn on *Let desktop apps access your microphone*.

Windows asks once for each new version. To pin the app, right-click
**Open Timegrapher.exe** and choose **Pin to Start**.

## Use the Command Line Tool

Open a terminal in the **Command Line** folder and run
`.\timegrapher.exe --help`. Keep `timegrapher-mcp.exe` beside
`timegrapher.exe`: the server runs it.

## Add It to Claude Desktop

Double-click **Claude Desktop\Open Timegrapher.mcpb**, or drag it into Claude
Desktop's window, and choose **Install**. It holds both programs, so nothing
else needs installing. See [Claude Desktop](../../docs/user-guide/26-claude-desktop.md) in the User Guide.

## Read the User Guide

The **User Guide** folder holds the manual, as pages that open in your
browser without an internet connection.

- [Contents](../../docs/user-guide/README.md): every button, pane and
  function, what it does, and why you'd use it
- [Your First Take](../../docs/user-guide/02-your-first-take.md): from
  opening the app to a saved take

The **Reference** folder holds three more pages:

- [Installing and updating](../../docs/reference/install.md)
- [The MCP server](../../docs/reference/mcp.md), for AI chat apps
- [The agent interface](../../docs/reference/agent-interface.md): the command line's JSON
