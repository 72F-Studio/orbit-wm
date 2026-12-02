#!/usr/bin/env bash
# Shortcut for compositor/session/install.sh. Options are passed through.
# SPDX-License-Identifier: GPL-3.0-only
exec "$(dirname -- "$(readlink -f -- "$0")")/compositor/session/install.sh" "$@"
