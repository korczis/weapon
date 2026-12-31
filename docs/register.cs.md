<!-- of: b75f6f85 -->
# Redakční pravidla

*[English](register.md)*

Hlas, kterým mluví každý povrch weaponu: web, `PAPER.md`, soubory README,
případy použití a aplikace. Váže každý text, ale žádný program ho nekontroluje: dělá to recenzent. Řádek, který ho poruší, je vada. Existuje proto, že čtenář není amatér. Je to
operátor, člověk od zásahů, obránce nebo auditor a často přichází po špatném dni:
po průniku, ransomwaru, vydírání nebo ovládnutém vnitřním systému. Z jediné věty pozná,
zda autor stál tam, kde stojí on. Důvěru budí vážnost. Získáváme ji tím, že
pojmenujeme selhání a doložíme kontrolu, nikdy přídavnými jmény.

České texty drží totéž česky: anglické příklady níže jsou doslovné, protože zákaz platí pro ně.

## Co vede každý text

**Pojmenovat selhání. Doložit kontrolu. Uvést mez.** Každé tvrzení na každém povrchu je jeden
z těchto tří kroků. Tvrzení, které není žádným z nich, se škrtá.

## Pravidla

1. **Uvést mechanismus, ne náladu.** Co věc dělá a co odmítne, ne „powerful“,
   „robust“, „enterprise-grade“, „comprehensive“. Tvrzení, za kterým stojí cesta k souboru v Leanu,
   má větší váhu než deset přídavných jmen.
2. **Selhání pojmenovat přímo.** Průnik, ovládnutí, obchvat, rozsah škod, postup sítí,
   doba pobytu, únik dat, zmatený zástupce. Ne „incident“, „situation“, „challenge“,
   „journey“. Pravé jméno zní tvrdě, a o to jde.
3. **Doložit, nebo omezit; nikdy jen tvrdit.** Každé bezpečnostní tvrzení buď odkazuje na svůj důkaz,
   test či zdroj, nebo je zřetelně označené jako zatím nehotové („in progress“, „tracked“, „tested, not
   proven“). Poctivé „zatím ne“ je věrohodnější než sebejisté „ano“. Je to
   metoda samotného článku (§6, §7.4) a platí všude.
4. **Mez uvést vedle tvrzení.** Odmítnutý `exec` se zapisuje; `list`, který uspěl, ne.
   Požadavek, který je víc než čtení, potřebuje místní token; proces téhož uživatele ho může přečíst.
   Na vzdáleném `/rhai` a v živém editoru se token pro `sh()` porovnává podle hodnoty, což je otestované v
   laboratoři o dveřích, ale nedokázané v Leanu. Federace volá nástroje souseda naživo; zatím je nenabízí jako
   vlastní spustitelné schopnosti weaponu. Říct to jedním dechem se schopností, ne v poznámce pod čarou.
5. **Krátké oznamovací věty, sloveso vpředu.** „Zjišťování vaše soubory rozebere. Žádný nespustí.“ Jedna myšlenka
   na větu. Tečka udělá práci, kterou vykřičník jen předstírá.
6. **Druhá osoba pro důsledek, třetí pro mechanismus.** „Co už má protivník, který umí číst vaše
   prostředí“ (oni) proti „jediný konstruktor povolení je vydá, jen když kontrola
   proběhla“ (systém). Nástroj nemá pocity, nevyprávějte o nich.
7. **Čísla nesou váhu a mají datum.** „Pět tříd skrytého zneužití“.
   Nikdy „comprehensive“. Údaj odvozený ze sestavení se cituje; údaj napsaný rukou je
   vada. Netvrdit, že je pokrytí dosažené, když ho gate nedosáhl.
8. **Etika je hranice, ne omluva.** „Jen oprávněné systémy. `exec` je z výroby vypnutý a potřebuje token. Sken, o který weapon požádáte, začne jen uvnitř zakázky.“ Stroze a s konečnou platností. Žádný odstavec plný rozpaků, žádná zeď výhrad.
9. **Začít pohledem protivníka tam, kde je pravdivý.** „Váš `justfile` je předem napsaná
   mapa postupu sítí.“ Ukázat známou věc jako hrozbu. Tam, kde je to přesné,
   ne pro efekt.
10. **Každý odborný výraz vede na svou stránku.** Hrdlo odchozího provozu, kontrola exec, `EgressPermit`, ATT&CK
    T1059. Přímé pojmenování funguje, jen když je tvrdé slovo jedno kliknutí od své definice.

## Zakázaná slova (škrtat na místě)

- Superlativy a reklama: awesome, powerful, robust, magic, effortless, seamless, delightful,
  supercharge, unleash, level up, next-gen, military-grade, enterprise-grade, unstoppable.
- Uklidňování: „don't worry“, „peace of mind“, „simply“, „just“, „easy“, „no setup
  needed“, „one click“. Zlehčování kolem bezpečnosti je pro tohoto čtenáře varovný znak.
- Hračkářství: útulné „your dev workspace“, přátelská slovesa na dlaždicích („Explore!“, „Play“,
  „Try“, „Discover magic“), maskoti, emoji, vykřičníky, barevné přechody pro samotný
  efekt, hra na hackery (lebky, terminálová zelená, „pwn“).
- Hollywood: osamělý geniální hacker, dramatický odpočet. Skutečný model protivníka je „schopný
  systém, který jedná rychleji, než na něj lidé stačí dohlížet, a zaměňuje pravděpodobnost za
  důkaz“ (§5.2). Mění se ekonomika, exploit ne.
- Vršení výhrad: „might possibly help you potentially“.

## Tvrzení, která nesmíte použít

Byla by vymyšlená nebo přehnaná. weapon zprostředkovává schopnosti a je to výzkumné dílo,
ne služba.

- Služba, která řeší průnik, izoluje, dešifruje, zajišťuje forenzní stopy nebo provozuje SOC. weapon dělá
  **zjišťování, spouštění přes kontrolu, skeny uvnitř zakázky, porovnání dvou skenů, reakce na
  jejich události, auditní log,
  volání připojených serverů a knihoven, spouštění několika nainstalovaných programů, třeba nmapu, a skládání
  v Rhai**.
  Důkazy **ne**zajišťuje, neizoluje, neopravuje ani nedešifruje. Případ použití, který se dotýká živého
  incidentu, musí říct, který krok weapon dělá a který ne.
- Dodávaná sada detekčních pravidel pro SIEM. Detekce a mapa ATT&CK jsou obsah článku
  a samostatné soubory v `demo/detect/`: metoda a ukázka, ne funkce produktu.
- Že weapon nabízí nástroje souseda jako vlastní plnohodnotné spustitelné schopnosti. weapon volá
  nástroje souseda naživo (`weapon call`, `weapon react`); zatím je neposkytuje přes
  vlastní `invoke`.
- Že schopnost označená `medium` je bezpečná nebo že weapon najde každý nebezpečný skript. Označení
  pomáhá operátorovi a vychází z textu. `medium` znamená: v textu, který weapon dokázal sledovat, není žádný
  příkaz ze seznamu. Nedokazuje to, že neuškodí. Kód, který weapon nečte, se uvede a neposuzuje,
  takže toho, kdo může do pracovního stromu zapsat program, to nezastaví. Hranicemi jsou token pro
  exec, režim elevated a zakázka.
- Oprávnění pro čtení, potvrzení každého rizikového volání, auditní log, který sám prozradí každou pozdější změnu, kill switch: nic z toho neexistuje.
  Log je řetěz otisků a přepsaný soubor prozradí, jen když je otisk uložený jinde. Nálezy vlastního auditu
  F1–F5 uzavírají testy; pravidlo o původu z F1, určení nebezpečí z F4 a pravidlo o řetězu logu jsou navíc dokázané, na modelech. Každé tvrdit jen
  s jeho mezí z `PAPER.md` §6.
- Vymyšlení klienti, incidenty, citace, čísla, certifikáty nebo jakákoli doba odezvy či úspora, kterou
  nic v repozitáři neměří.

## Služby

Služby (`site/i18n/services/`) jsou práce, kterou dělají lidé na základě písemného pověření; weapon a
prismatic jsou nástroje, které k ní používají. Tvrzení výše dál váže to, co stránka říká o nástrojích.

- Stránka služby uvádí, co přinese klient, co dostane, právní základ a kde služba
  končí. `weapon-site data` odmítne tu, které něco z toho chybí.
- Slibuje zjištění s jeho zdrojem, nikdy výsledek: žádné „prevented“, žádné „protects“, žádný
  slib, že třetí strana něco odstraní.
- Soukromé zdroje, schránka nebo uzavřený profil, se čtou jen se souhlasem toho, komu patří.
- Slova klienta se objeví jen od skutečného klienta, který s tím souhlasil. Ukázková citace je vymyšlená
  citace.
- Kontakt je jedna adresa, zapsaná jednou v `site/i18n/site.toml` (`[services.contact]`); každá
  stránka i její JSON-LD ji čtou odtud. Neslibuje dobu odpovědi.

## Úvodní stránka

Vršek úvodní stránky mluví za lidi, ne za software (vlastník, 2026-12-30: „delame
veci, kdyz je pruser, umime, neptame se, nemluvime o tom“). Říká, že bereme problémy, které
jiní nevezmou, že víme, co dělat, že se neptáme a že nemluvíme.

- Váže ji pravidlo `project.home-page-speaks-for-the-cell`: krádež identity, ransomware a
  vydírání jsou pojmenované a operace stojí hned pod tím, před službami a nástroji.
- Nejmenuje žádný nástroj: žádný skener, žádné rádio, žádné skripty. Ty stojí na stránce níž. Test
  jejich jména odmítne v titulku, v úvodu i v popisu stránky.
- „Neptáme se“ je diskrétnost ohledně toho, jak se klient do situace dostal. Podepsané pověření a právní
  základ se žádají vždy a říká to tentýž blok.
- Pojmenovává druhy průšvihů, které popisují operace, a neslibuje výsledek.

## Ukázka přepisu

Předtím: „A CEH & purple-team toolkit for your dev workspace. Safe by default! 🔒“

Potom: „Vaše vývojářské prostředí je cíl útoku. weapon zapíše, co v něm najde: recepty, binárky a skripty, které napsal váš tým, a kontroly, jež omezují jejich použití, umístí do
cesty, kterou se spouštějí: kontrolu exec a hrdlo odchozího provozu, dokázané v Leanu 4 a otestované proti
vlastnímu obchvatu. ‚Safe by default‘ se rozpadá, když žije v próze; tady je v kódu a říkáme, co ještě hotové není.“
