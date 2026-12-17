# Créditos e licenças de terceiros

O Nori é licenciado sob a [MIT](LICENSE).

- **Serpantinum** (ilyamiro, AGPL-3.0) inspirou o projeto. O módulo de áudio (`serp/src/audio.rs`) foi **reescrito do zero** em 17/12/2026, a partir apenas da interface
  que o resto do Nori consome (comandos `toggle|up|down|status|watch` e o JSON da barra) e da documentação pública do `wpctl` e do `pactl`; nenhum código do Serpantinum foi
  copiado ou traduzido para ele. Versões anteriores do arquivo (histórico do git, até o commit `e8d4975`) diziam "baseado no bspwm-audio do Serpantinum": se **outro** trecho
  do repositório foi derivado de código AGPL, esse trecho continua sob a AGPL-3.0. Quem puder confirmar a origem dos demais arquivos deve registrar aqui.
- As dependências Rust resolvidas (`serp/Cargo.lock`) têm licenças variadas, todas permissivas ou de copyleft fraco por arquivo (MIT, Apache-2.0, BSD-2-Clause, ISC, MPL-2.0, CC0-1.0, Unicode…). Exemplos que um resumo "MIT ou Apache" omitiria: `rav1e` (BSD-2-Clause), `rustls-webpki` e `ring` (ISC / Apache-2.0 AND ISC), um pacote MPL-2.0. A lista completa, com versões, está em [docs/third-party-licenses.md](docs/third-party-licenses.md) e é gerada por `scripts/licenses.sh`. Ao distribuir binários, inclua os avisos de copyright dessas licenças.
- O logo do Arch Linux usado pelo `nori fetch` é marca registrada do projeto Arch.
