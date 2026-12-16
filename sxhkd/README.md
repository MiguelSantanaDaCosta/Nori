# sxhkd/

`sxhkdrc` é **gerado** pelo `serp apply` a partir do registro de atalhos em `serp/src/keybinds.rs` (`BINDS`) e dos atalhos que você mudou em
`settings.toml` (`[keybinds]`). **Não edite à mão**: mude em *Atalhos* no configurador ou com `serp keys set ID "super + x"`.

```bash
serp keys list                       # todos os atalhos, por grupo
serp keys set power "super + shift + q"
serp keys reset power
```

Para adicionar um atalho novo, acrescente uma linha `b!(id, grupo, descrição, combinação, comando)` em `keybinds.rs`.

Manual: [06 Sessão bspwm](../docs/manual/06-sessao-bspwm.md).
