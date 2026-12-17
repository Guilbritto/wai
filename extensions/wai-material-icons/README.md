# <img src="icon.png" width="32"> Material Icon Theme

Material Icon Theme file and folder icons in Files and Search

![Files tree with Material Icon Theme icons](docs/files.png)

## What it does

The file and folder icons of [Material Icon Theme](https://github.com/material-extensions/vscode-material-icon-theme) (v5.41.0, MIT, see `LICENSE`) in wai's Files tree and Search results, in colour.

`material-icons.json` is the package's `dist/material-icons.json`, trimmed to the keys wai reads, with the icon paths made relative to it. The icons are the package's `icons/` folder, unchanged.

## How to use it

A theme-only extension: no process, no permissions. Install and enable it; turn it off to get wai's own icons back. It needs wai with extension API 1.21 (`contributes.icon_themes`).

To choose among several icon themes, use Settings > Appearance > Icon theme (`Automatic` takes the first enabled extension that has one), or `icons = "wai-material-icons"` under `[theme]` in `settings.toml`.

![Settings > Appearance > Icon theme set to Material Icon Theme](docs/icon-theme.png)

## Requirements

None. It needs wai with extension API 1.21 or newer.

## Permissions

None.

Icon: the Material Icon Theme logo by Philipp Kief, CC BY 4.0
