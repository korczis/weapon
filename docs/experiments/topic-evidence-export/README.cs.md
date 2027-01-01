<!-- of: a990ed10 -->
# Export případu: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad z tématu [evidence-export](../../../site/i18n/topics/evidence-export.toml) ve třech částech:

- co v jednom exportu po sedmi změnách najdou tři příjemci, se skutečnými otisky SHA-256 a podpisy Ed25519;
- kolik řádků journalu ještě nechrání žádný podpis, podle vzdálenosti mezi dvěma podpisy;
- jaká je pravděpodobnost, že falešnou minulost podepíší všichni svědci, když jejich selhání nemají společnou
  příčinu nikdy, v desetině, nebo v polovině případů. S rovnicí se porovnává pevná řada losování.

```sh
node docs/experiments/topic-evidence-export/run.mjs
```

Případ, změny i pravděpodobnosti jsou vymyšlené a nepopisují žádného klienta. Skript je druhou implementací
pravidel a weapon nespouští. Tytéž změny předkládají programu `weapon-verify`
[jeho testy](../../../crates/weapon-verify/tests/verify.rs). Každé číslo skript hledá v anglickém i českém
textu článku a skončí s kódem 1, když některé chybí.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
