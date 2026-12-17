#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Inventário reproduzível das dependências Rust resolvidas (nome, versão, licença declarada), a partir do Cargo.lock.
# Uso: scripts/licenses.sh > docs/third-party-licenses.md
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../serp"
echo "# Dependências Rust e licenças declaradas"
echo
echo "Gerado por \`scripts/licenses.sh\` a partir do \`serp/Cargo.lock\` (\`cargo metadata --locked\`). A licença é a **declarada** no manifesto de cada pacote; confira o texto original antes de redistribuir."
echo
echo "| Pacote | Versão | Licença declarada |"
echo "|---|---|---|"
cargo metadata --locked --format-version 1 | jq -r '.packages | map(select(.source != null)) | sort_by(.name, .version)[] | "| \(.name) | \(.version) | \(.license // "NÃO DECLARADA") |"'
echo
echo "## Resumo por licença"
echo
cargo metadata --locked --format-version 1 | jq -r '.packages | map(select(.source != null)) | group_by(.license // "NÃO DECLARADA") | map({l: (.[0].license // "NÃO DECLARADA"), n: length}) | sort_by(-.n)[] | "- \(.l): \(.n)"'
