<!-- of: dc009b7c -->
# Flow a dva skeny po sobě: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [scan-flows](../../../site/i18n/topics/scan-flows.toml):

- kdy je hotový pohled na první a na poslední nalezený stroj, ve třech rozsazích;
- na kolik strojů dojde během deseti minut;
- že dvojnásobek delší části není nikdy menší než obě části dohromady.

```sh
node docs/experiments/topic-scan-flows/run.mjs
```

Rozsahy jsou vymyšlené a nic se neodesílá. Čas je počet dotazů dělený rychlostí. Každý krok flow má její
polovinu a volný druhý krok si bere čekající stroje, nejvýš 256, jako to dělá
[flow.rs](../../../crates/weapon-flow/src/flow.rs). Skript weapon nespouští.

Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.
`numbers.json` uvádí čísla, která dokládá pro tento článek. `--write` seznam po změně příkladu obnoví.
