<!-- of: f979e7dd -->
# Flow a dva skeny po sobě: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [scan-flows](../../../site/i18n/topics/scan-flows.toml):

- kdy je hotový pohled na první a na poslední nalezený stroj, ve třech rozsazích;
- totéž s čekáním na konci každé úlohy prvního skeneru;
- na kolik strojů dojde během deseti minut;
- že úlohy flow nikdy nemají dohromady víc než danou rychlost a že flow neskončí dřív než oba skeny.

```sh
node docs/experiments/topic-scan-flows/run.mjs
```

Rozsahy jsou vymyšlené a nic se neodesílá. Čas je počet dotazů dělený rychlostí a čekání deset
sekund je předpoklad. Skript opakuje pravidla ze [steps.rs](../../../crates/weapon-flow/src/steps.rs) v JavaScriptu:
úloha dostane rychlost, kterou při jejím spuštění žádný jiný krok nepotřebuje, a vezme si aspoň minutu práce. Volný druhý
krok si bere čekající stroje, nejvýš 256, jako ve [flow.rs](../../../crates/weapon-flow/src/flow.rs). Skript weapon nespouští.

Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.
`numbers.json` uvádí čísla, která dokládá pro tento článek. `--write` seznam po změně příkladu obnoví.
