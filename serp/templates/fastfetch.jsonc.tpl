// GERADO pelo serp — não edite. Use:  fastfetch -c {{root}}/generated/fastfetch.jsonc
// (o logo é o mesmo do `serp fetch`, congelado; o `serp fetch` é a versão que gira)
{
  "$schema": "https://github.com/fastfetch-cli/fastfetch/raw/dev/doc/json_schema.json",
  "logo": {
    "type": "file-raw",
    "source": "{{root}}/generated/nori-logo.ans",
    "padding": { "top": 1, "left": 1, "right": 4 }
  },
  "display": {
    "separator": "  ",
    "color": {
      "keys": "38;2;{{primary_rgb}}",
      "title": "38;2;{{primary_rgb}}",
      "separator": "38;2;{{outline_rgb}}",
      "output": "38;2;{{text_rgb}}"
    },
    "key": { "width": 11 },
    "bar": { "char": { "elapsed": "▰", "total": "▱" }, "width": 10 },
    "percent": { "type": 3 }
  },
  "modules": [
    { "type": "title", "color": { "user": "38;2;{{primary_rgb}}", "at": "38;2;{{subtext_rgb}}", "host": "38;2;{{secondary_rgb}}" } },
    { "type": "separator", "string": "─" },
    { "type": "os", "key": "󰣇  SO" },
    { "type": "kernel", "key": "󰌽  Kernel" },
    { "type": "uptime", "key": "󰅐  Uptime" },
    { "type": "packages", "key": "󰏖  Pacotes" },
    { "type": "shell", "key": "  Shell" },
    { "type": "wm", "key": "󰖲  WM" },
    { "type": "terminal", "key": "󰆍  Terminal" },
    { "type": "cpu", "key": "󰍛  CPU" },
    { "type": "gpu", "key": "󰢮  GPU" },
    { "type": "memory", "key": "󰘚  Memória", "format": "{used} / {total}  {percentage}" },
    { "type": "disk", "key": "󰋊  Disco", "folders": "/", "format": "{size-used} / {size-total}  {size-percentage}" },
    { "type": "battery", "key": "󰁹  Bateria" },
    "break",
    { "type": "colors", "symbol": "block", "paddingLeft": 0, "block": { "range": [1, 6] } }
  ]
}
