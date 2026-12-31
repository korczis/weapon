<!-- of: 84a4da53 -->
# Výuka na opakovatelných cvičeních: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad aplikace
[security-research-teaching](../../../site/i18n/applications/security-research-teaching.toml) ve dvou částech:

- pravděpodobnost, že kurzem projde student, který látku neumí, pro několik počtů variant laboratoře,
  s jednou laboratoří na celý modul nebo s novou variantou pro každou úlohu; totéž pro schopného
  studenta, pro agenta a s jednou změnou pod dohledem;
- malou bránu nad šestnácti adresami ([gate.shared.mjs](gate.shared.mjs)) s osmi nasazenými chybami
  a kolika z nich si všimnou čtyři sady testů. Skript bránu, její chyby i všechny požadavky opravdu spustí.

```sh
node docs/experiments/application-security-research-teaching/run.mjs
```

Kurz, studenti i pravděpodobnosti jsou vymyšlené. Brána je výukový model, ne brána weaponu; do té nasazuje
chyby [jiný pokus](../scope-gate/README.md). Skript přečte článek, hledá každé číslo v anglickém i českém
textu a skončí s kódem 1, když některé chybí. weapon nespouští.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
