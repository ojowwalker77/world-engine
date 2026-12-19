# Balance report

Seed 3, rift floor land, 30 ha, latitude 3. 20 years in 48.0 s (0.4 years a second).

## Warnings

- sodom_apple never takes hold: it grows wild here but never covers more than 0.01% of the land
- sycamore_fig has not settled: 1.9% then 1.1% over the last 12 years (still shrinking)
- buffalo breeds too fast: 7 born in 7.2 animal-years on the land, more than mothers could bear (6)

## Checks against the real world

- ok: rain: 105 % of the climate's yearly rain (real range 85 to 115). Source: the land's own climate; a long run of daily weather should give back its mean
- ok: drought: 11.7 % of days (real range 5 to 30). Source: McKee, Doesken & Kleist 1993 (standardized precipitation index): about 16% of the time is moderate drought or worse
- ok: lightning: 4.39 strikes per km² a year (real range 0 to 40). Source: LIS/OTD flash climatology (Cecil et al. 2014): East Africa away from Lake Victoria sees under ~40 flashes per km² a year, a quarter of them to ground; the wettest spot on Earth, Lake Maracaibo, 233 (Albrecht et al. 2016)
- ok: fire: 5.70 % of the land (real range 1 to 40). Source: Archibald et al. 2009 (Global Change Biology 15:613): southern African savannas with 400 to 900 mm of rain burn from a few percent up to about 40% a year
- ok: termite mounds: 15.4 % more (real range 0 to 60). Source: Pringle et al. 2010 (PLoS Biology 8:e1000377): at Mpala, Kenya, mound soils hold 70% more nitrogen and 84% more phosphorus than the soil off them, and tree leaves within 5 m of a mound 19% more nitrogen
- ok: woody cover: 60.6 % of rain-fed ground (real range 0 to 67.1). Source: Sankaran et al. 2005 (Nature 438:846): below 650 mm of rain, woody cover in African savannas is at most 0.14 × rain − 14.2 %; sites where trees reach groundwater, riparian or flooded ground were left out, since there the rain does not set the water
- ok: grass: 0.20 g dry matter per m² per mm (real range 0.10 to 1.50). Source: Deshmukh 1984 (J. Applied Ecology 21:651) and Le Houérou 1984 (J. Arid Environments 7:213): East and southern African grassland makes about 0.1 to 1.5 g/m² of grass per mm of rain
- ok: plant-eaters: 97.2 % of what the rain carries (real range 33 to 300). Source: Coe, Cumming & Phillipson 1976 (Oecologia 22:341): large plant-eater biomass in African savannas follows rain, log10 kg/km² = 1.685 log10 mm − 1.095
- ok: animal budget: 0 animals (real range 0 to 0). Source: bookkeeping: every animal that comes or is born either is still here, left or died
- ok: food budget: 0 months (real range 0 to 0). Source: bookkeeping: a month's grazing can't pass the food on the land
- FAILS (known): life settles: 3 warnings (real range 0 to 0). Source: a world left alone should settle: kinds that belong keep their ground, none takes it all. Known: the rift's plants wait on animals: sodom apple only takes bare, trampled ground and sycamore figs need birds, bats and monkeys to carry their seed along the river (trampling and seed carrying are next)

## Things nobody wrote

Patterns real savannas show that no rule here writes directly. A tick needs the detector to fire and no rule to produce it.

0 of 11 emerged; 5 not yet; 0 can't tell; 3 written in; 3 wait for brains

### Now (land and plant loops)

- [ ] Fire leaves a patchwork: not yet (Parr & Andersen 2006 (Conserv Biol 20:1610); Laris 2002 (Hum Ecol 30:155)). Fires burn some ground and miss the rest, so the land is a quilt of fresh scars, older burns and ground that has not burned in a long time. Test: three fire ages (burned in the last 3 years, burned earlier, never burned) each on 5% of the land or more, from 5 or more separate scars. This run: 1% burned in the last 3 years, 56% earlier, 43% never; 756 separate scars.
- [ ] Wet years feed next year's fires: not yet (van Wilgen et al. 2004 (Conserv Biol 18:1533); Archibald et al. 2009 (Glob Change Biol 15:613)). A wet year grows tall grass; it cures in the dry season and the year after burns more. Test: correlation of a year's rain with the next year's burned area of 0.4 or more, over 8 or more years. This run: r = 0.30 over 19 pairs of years, 33.7 ha burned in all.
- [ ] Grazers make firebreaks: not yet (Archibald et al. 2005 (Ecol Appl 15:96); Waldram et al. 2008 (Ecosystems 11:101)). Where animals keep the grass short there is little to burn, so fire skips the heavily grazed ground. Test: the hardest-grazed quarter of rain-fed grassland burns at most 0.7 times as often as the lightest-grazed quarter. This run: hardest-grazed quarter burns 0.7% of years, lightest 0.6%.
- [ ] Grazing lawns: not yet (McNaughton 1984 (Am Nat 124:863); Hempson et al. 2015 (Science 350:1056)). Patches grazed again and again stay short, green and rich, and the animals keep coming back to them year after year. Test: the hardest-grazed tenth of grassland (second half of the run) is 0.8 times as tall as the rest or less, 1.1 times as rich in protein or more, and 30% of it is the same ground as the year before. This run: 1.08 times as tall, 1.06 times the protein, 10% the same ground as the year before.
- [ ] Bushes thicken under heavy grazing: not yet (Roques, O'Connor & Watkinson 2001 (J Appl Ecol 38:268); van Auken 2009 (J Environ Manage 90:2931)). Hard grazing thins the grass: less competition for woody seedlings and less fuel to burn them back, so bushes close in. Test: woody cover on the hardest-grazed quarter of rain-fed ground gains 3 points or more over the lightest-grazed quarter during the run. This run: woody cover -7.1 points on the hardest-grazed quarter, -7.1 on the lightest.
- [ ] Trees come up in fire-free gaps: written in (Higgins, Bond & Trollope 2000 (J Ecol 88:213)). Young trees only grow out of the flames' reach where fire leaves them alone for some years. Test: ground that gained a tenth of tree cover is 1.2 times as likely as the land as a whole to have never burned. This run: 482 cells gained trees; 83% of them never burned, against 43% of the land. Written in by: fire burns back any tree younger than its kind's fire_escape_years (plants.rs, Traits::fire_escape_years), so trees gaining where fire stays away follows from that one rule.
- [ ] Termite mounds are fertile islands: written in (Pringle et al. 2010 (PLoS Biol 8:e1000377); Sileshi et al. 2010 (Agric Ecosyst Environ 135:16)). Termites carry nitrogen home, so the mounds grow greener, richer plants than the ground around. Test: 1.3 times the given-back nitrogen on mounds as around them. This run: 30.31 g N/m² on mounds, 1.11 around. Written in by: termites carry what they forage home to the mound's soil (fields.rs, termites_month).

### Waits for brains (animals choosing)

- [ ] Herds form: written in (Hamilton 1971 (J Theor Biol 31:295); Fryxell et al. 2007 (Nature 449:1041)). Animals bunch together because each is safer near others, with no rule telling them to. Test: none yet: needs animals that move on their own. This run: every animal comes onto the land in a group and moves with it. Written in by: the stand-in group rule: animals arrive and move as groups (animals/mod.rs, Group); no animal chooses to join.
- [ ] Waterholes are dangerous: waits for brains (Hopcraft, Sinclair & Packer 2005 (J Anim Ecol 74:559); Valeix et al. 2009 (Ecology 90:23)). Prey must come to drink, so lions hunt where the water is and kills cluster there. Test: kills by land hunters per hectare within 40 m of water twice those elsewhere, from 5 kills or more. This run: 117 kills (90 at the water); 7.8 times the rate per hectare at the water.
- [ ] Bare rings around water: waits for brains (Lange 1969 (J Range Manage 22:396); Andrew 1988 (Trends Ecol Evol 3:336)). Animals that must drink graze hardest near the water, leaving a ring of bare, trampled ground that thickens into grass farther out. Test: in dry months, grass within 40 m of water is 0.8 times that beyond 120 m or less, and grazing 1.5 times as hard. This run: grass 0.024 kg/m² near water, 0.021 far; grazing 8.8 times as hard near.
- [ ] Grazers gather on mounds: waits for brains (Mobæk et al. 2005 (J Zool 267:97); Davies et al. 2016 (Ecography 39:1)). The richer grass on termite mounds draws grazers, which feed there more than on the ground around. Test: grazing per m² on mounds 1.3 times that around them. This run: 0.89 times the grazing on mounds as around.


## Plants (cover, % of the land: year 1, middle, last year)

- grass: 0.0, 0.0, 0.0
- reed: 10.9, 11.0, 11.0
- shrub: 0.0, 0.0, 0.0
- oak: 0.0, 0.0, 0.0
- willow: 0.0, 0.0, 0.0
- acacia: 28.6, 28.6, 31.3
- fever_tree: 9.4, 9.0, 8.4
- red_oat_grass: 0.7, 0.6, 0.7
- star_grass: 0.2, 0.2, 0.2
- guinea_grass: 1.6, 2.3, 3.1
- wire_grass: 23.1, 24.2, 22.2
- salt_grass: 5.0, 4.9, 5.0
- sedge: 4.8, 4.8, 4.9
- papyrus: 0.4, 0.4, 0.4
- sodom_apple: 0.0, 0.0, 0.0
- leleshwa: 0.0, 0.0, 0.0
- croton: 2.6, 2.7, 2.5
- toothbrush_bush: 28.0, 26.0, 24.8
- raisin_bush: 4.7, 4.1, 4.0
- aloe: 0.3, 0.4, 0.3
- sansevieria: 0.3, 0.4, 0.4
- whistling_thorn: 0.2, 0.2, 0.2
- commiphora: 1.2, 0.9, 0.6
- candelabra: 20.2, 19.3, 18.0
- doum_palm: 2.2, 2.2, 2.0
- sycamore_fig: 2.2, 1.9, 1.0
- desert_date: 9.1, 8.9, 8.3

Termite mounds: 1.86 per ha. On the mounds against the ground their colonies forage, over the last year: nutrients given back 30.94 / 1.10 g N per m², grass 0.060 / 0.071 kg per m², its protein 7.0 / 8.1%, woody cover 86 / 77%, protein in leaves within browsing reach 18.9 / 16.4%

Dead wood lying on the land, kg per m² (t/ha is ten times that), mean and the cell with most: 0.62 / 3.2, 0.69 / 4.8, 0.72 / 4.6

Nutrients given back to the soil (dung, carcasses, ash), g N per m², mean and richest cell: 0.99 / 55.7, 1.85 / 295.9, 2.02 / 520.2

## Animals (on the land, mean; what the country around carries on ground this size)

- zebra: 0.4; 0.5
- wildebeest: 1.1; 0.9
- buffalo: 0.4; 0.3
- gazelle: 0.6; 0.7
- impala: 1.0; 1.0
- giraffe: 0.0; 0.1
- warthog: 0.2; 0.3
- elephant: 0.1; 0.1
- hippo: 0.0; 0.0
- lion: 0.0; 0.0
- leopard: 0.0; 0.0
- cheetah: 0.0; 0.0
- wild dog: 0.0; 0.0
- hyena: 0.1; 0.1
- jackal: 0.1; 0.1
- baboon: 0.7; 0.5
- vulture: 0.0; 0.0
- flamingo: 0.0; 0.0
- crocodile: 0.0; 0.0

## Arrivals, departures, births and deaths (whole run)

- baboon arrived: 1975
- baboon left: 1960
- baboon born: 2
- baboon died (killed by hyena): 3
- baboon died (killed by jackal): 9
- baboon died (killed by leopard): 5
- buffalo arrived: 1643
- buffalo left: 1648
- buffalo born: 7
- buffalo died (killed by hyena): 1
- buffalo died (killed by lion): 1
- cheetah arrived: 19
- cheetah left: 17
- cheetah died (starved): 2
- crocodile arrived: 12
- crocodile left: 12
- elephant arrived: 393
- elephant left: 393
- gazelle arrived: 884
- gazelle left: 883
- gazelle born: 9
- gazelle died (killed by hyena): 5
- gazelle died (killed by jackal): 3
- gazelle died (killed by leopard): 1
- gazelle died (killed by lion): 1
- giraffe arrived: 125
- giraffe left: 125
- hippo arrived: 90
- hippo left: 91
- hippo born: 1
- hyena arrived: 793
- hyena left: 792
- hyena born: 2
- hyena died (starved): 3
- impala arrived: 2799
- impala left: 2789
- impala born: 11
- impala died (killed by cheetah): 1
- impala died (killed by hyena): 12
- impala died (killed by jackal): 5
- impala died (killed by leopard): 2
- impala died (killed by lion): 1
- jackal arrived: 353
- jackal left: 352
- jackal born: 3
- jackal died (starved): 4
- leopard arrived: 56
- leopard left: 56
- lion arrived: 171
- lion left: 171
- vulture arrived: 603
- vulture left: 603
- warthog arrived: 512
- warthog left: 497
- warthog born: 16
- warthog died (killed by crocodile): 2
- warthog died (killed by hyena): 23
- warthog died (killed by leopard): 2
- warthog died (killed by lion): 4
- wild dog arrived: 59
- wild dog left: 49
- wild dog died (starved): 10
- wildebeest arrived: 4616
- wildebeest left: 4601
- wildebeest born: 11
- wildebeest died (killed by cheetah): 3
- wildebeest died (killed by hyena): 18
- wildebeest died (killed by leopard): 2
- wildebeest died (killed by lion): 2
- wildebeest died (killed by wild dog): 1
- zebra arrived: 1791
- zebra left: 1773
- zebra born: 7
- zebra died (killed by hyena): 10
- zebra died (killed by leopard): 2
- zebra died (starved): 2
- zebra died (thirst): 11

## Movement (hourly fixes, as collars take them; yardsticks for learned brains, not checks)

| species | km a day | hours moving | field |
|---|---|---|---|
| zebra | 0.6 | 25% |  |
| wildebeest | 0.5 | 21% |  |
| buffalo | 0.9 | 43% |  |
| gazelle | 0.4 | 11% |  |
| impala | 0.5 | 16% |  |
| giraffe | 0.7 | 34% | 20 to 22 % of hours moving (share of time walking, watched (Gitau et al. 2024)) |
| warthog | 0.4 | 14% |  |
| elephant | 1.1 | 48% | 8.7 to 11.2 km a day (median daily displacement from hourly GPS fixes, Etosha (Polansky et al. 2013)) |
| hippo | 0.8 | 42% |  |
| lion | 0.7 | 18% |  |
| leopard | 0.7 | 16% |  |
| cheetah | 0.5 | 12% |  |
| wild dog | 1.0 | 17% |  |
| hyena | 0.8 | 20% |  |
| jackal | 0.6 | 15% |  |
| baboon | 0.6 | 21% | 5 to 6 km a day (troop day range, Mpala, GPS on every member (Strandburg-Peshkin et al. 2017)) |
| vulture | 0.0 | 0% |  |
| crocodile | 0.1 | 0% |  |

## Events (whole run)

- animal_born: 56
- animal_died: 151
- animals_arrived: 1315
- animals_left: 1314
- drought_began: 23
- drought_ended: 23
- dust_storm: 484
- fire_arrived: 12
- fire_started: 1
- flood: 52
- hunt: 360
- landslide: 11
- lightning_strike: 26
- quake: 2

## Weather

- rain 574 mm a year
- fire 1.7 ha a year (5.7% of the land)
