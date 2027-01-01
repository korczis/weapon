<!-- of: f68b3283 -->
# Prověření dodavatelů: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad služby
[supplier-vetting](../../../site/i18n/services/supplier-vetting.toml) ve třech částech:

- jakou hodnotu mají čtyři kontroly jednoho tvrzení ve třech situacích, jakou certifikát a obnova
  dohromady a v jakém rozmezí předpokládané pravděpodobnosti se obnova vyplatí;
- vážené součty tří dodavatelů vedle nezbytných podmínek, se stejnými vahami a s každou váhou
  zmenšenou na polovinu nebo zdvojnásobenou;
- co hlásí opakované čtení a pomalé zhoršování, které mu unikne.

```sh
node docs/experiments/service-supplier-vetting/run.mjs
```

Dodavatelé, pravděpodobnosti i náklady jsou vymyšlené a nepopisují žádného klienta ani skutečného
dodavatele. Skript přečte článek, hledá každé číslo v anglickém i českém textu a skončí s kódem 1, když
některé chybí. weapon nespouští.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
