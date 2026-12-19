# Balance report

Seed 3, rift floor land, 30 ha, latitude 3. 20 years in 61.2 s (0.3 years a second).

## Warnings

- sodom_apple never takes hold: it grows wild here but never covers more than 0.01% of the land

## Checks against the real world

- ok: rain: 114 % of the climate's yearly rain (real range 85 to 115). Source: the land's own climate; a long run of daily weather should give back its mean
- ok: drought: 13.2 % of days (real range 5 to 30). Source: McKee, Doesken & Kleist 1993 (standardized precipitation index): about 16% of the time is moderate drought or worse
- ok: lightning: 4.73 strikes per km² a year (real range 0 to 40). Source: LIS/OTD flash climatology (Cecil et al. 2014): East Africa away from Lake Victoria sees under ~40 flashes per km² a year, a quarter of them to ground; the wettest spot on Earth, Lake Maracaibo, 233 (Albrecht et al. 2016)
- ok: fire: 4.86 % of the land (real range 1 to 40). Source: Archibald et al. 2009 (Global Change Biology 15:613): southern African savannas with 400 to 900 mm of rain burn from a few percent up to about 40% a year
- ok: termite mounds: 15.6 % more (real range 0 to 60). Source: Pringle et al. 2010 (PLoS Biology 8:e1000377): at Mpala, Kenya, mound soils hold 70% more nitrogen and 84% more phosphorus than the soil off them, and tree leaves within 5 m of a mound 19% more nitrogen
- ok: woody cover: 60.8 % of rain-fed ground (real range 0 to 67.1). Source: Sankaran et al. 2005 (Nature 438:846): below 650 mm of rain, woody cover in African savannas is at most 0.14 × rain − 14.2 %; sites where trees reach groundwater, riparian or flooded ground were left out, since there the rain does not set the water
- ok: grass: 0.37 g dry matter per m² per mm (real range 0.10 to 1.50). Source: Deshmukh 1984 (J. Applied Ecology 21:651) and Le Houérou 1984 (J. Arid Environments 7:213): East and southern African grassland makes about 0.1 to 1.5 g/m² of grass per mm of rain
- ok: plant-eaters: 81.4 % of what the rain carries (real range 33 to 300). Source: Coe, Cumming & Phillipson 1976 (Oecologia 22:341): large plant-eater biomass in African savannas follows rain, log10 kg/km² = 1.685 log10 mm − 1.095
- ok: animal budget: 0 animals (real range 0 to 0). Source: bookkeeping: every animal that comes or is born either is still here, left or died
- ok: food budget: 0 months (real range 0 to 0). Source: bookkeeping: a month's grazing can't pass the food on the land
- FAILS (known): life settles: 1 warnings (real range 0 to 0). Source: a world left alone should settle: kinds that belong keep their ground, none takes it all. Known: sodom apple only takes bare, trampled ground. Wild hooves step on each bit of this land well under once a year, too little to break the sward; it waits on people and their herds (cattle tracks, paths, kraals)

## Things nobody wrote

Patterns real savannas show that no rule here writes directly. A tick needs the detector to fire and no rule to produce it.

1 of 11 emerged; 4 not yet; 0 can't tell; 3 written in; 3 wait for brains

### Now (land and plant loops)

- [x] Fire leaves a patchwork: emerged (Parr & Andersen 2006 (Conserv Biol 20:1610); Laris 2002 (Hum Ecol 30:155)). Fires burn some ground and miss the rest, so the land is a quilt of fresh scars, older burns and ground that has not burned in a long time. Test: three fire ages (burned in the last 3 years, burned earlier, never burned) each on 5% of the land or more, from 5 or more separate scars. This run: 19% burned in the last 3 years, 39% earlier, 42% never; 496 separate scars.
- [ ] Wet years feed next year's fires: not yet (van Wilgen et al. 2004 (Conserv Biol 18:1533); Archibald et al. 2009 (Glob Change Biol 15:613)). A wet year grows tall grass; it cures in the dry season and the year after burns more. Test: correlation of a year's rain with the next year's burned area of 0.4 or more, over 8 or more years. This run: r = 0.24 over 19 pairs of years, 28.7 ha burned in all.
- [ ] Grazers make firebreaks: not yet (Archibald et al. 2005 (Ecol Appl 15:96); Waldram et al. 2008 (Ecosystems 11:101)). Where animals keep the grass short there is little to burn, so fire skips the heavily grazed ground. Test: the hardest-grazed quarter of rain-fed grassland burns at most 0.7 times as often as the lightest-grazed quarter. This run: hardest-grazed quarter burns 0.8% of years, lightest 0.7%.
- [ ] Grazing lawns: not yet (McNaughton 1984 (Am Nat 124:863); Hempson et al. 2015 (Science 350:1056)). Patches grazed again and again stay short, green and rich, and the animals keep coming back to them year after year. Test: the hardest-grazed tenth of grassland (second half of the run) is 0.8 times as tall as the rest or less, 1.1 times as rich in protein or more, and 30% of it is the same ground as the year before. This run: 0.97 times as tall, 1.07 times the protein, 16% the same ground as the year before.
- [ ] Bushes thicken under heavy grazing: not yet (Roques, O'Connor & Watkinson 2001 (J Appl Ecol 38:268); van Auken 2009 (J Environ Manage 90:2931)). Hard grazing thins the grass: less competition for woody seedlings and less fuel to burn them back, so bushes close in. Test: woody cover on the hardest-grazed quarter of rain-fed ground gains 3 points or more over the lightest-grazed quarter during the run. This run: woody cover -5.2 points on the hardest-grazed quarter, -6.5 on the lightest.
- [ ] Trees come up in fire-free gaps: written in (Higgins, Bond & Trollope 2000 (J Ecol 88:213)). Young trees only grow out of the flames' reach where fire leaves them alone for some years. Test: ground that gained a tenth of tree cover is 1.2 times as likely as the land as a whole to have never burned. This run: 845 cells gained trees; 86% of them never burned, against 42% of the land. Written in by: fire burns back any tree younger than its kind's fire_escape_years (plants.rs, Traits::fire_escape_years), so trees gaining where fire stays away follows from that one rule.
- [ ] Termite mounds are fertile islands: written in (Pringle et al. 2010 (PLoS Biol 8:e1000377); Sileshi et al. 2010 (Agric Ecosyst Environ 135:16)). Termites carry nitrogen home, so the mounds grow greener, richer plants than the ground around. Test: 1.3 times the given-back nitrogen on mounds as around them. This run: 22.69 g N/m² on mounds, 0.97 around. Written in by: termites carry what they forage home to the mound's soil (fields.rs, termites_month).

### Waits for brains (animals choosing)

- [ ] Herds form: written in (Hamilton 1971 (J Theor Biol 31:295); Fryxell et al. 2007 (Nature 449:1041)). Animals bunch together because each is safer near others, with no rule telling them to. Test: none yet: needs animals that move on their own. This run: every animal comes onto the land in a group and moves with it. Written in by: the stand-in group rule: animals arrive and move as groups (animals/mod.rs, Group); no animal chooses to join.
- [ ] Waterholes are dangerous: waits for brains (Hopcraft, Sinclair & Packer 2005 (J Anim Ecol 74:559); Valeix et al. 2009 (Ecology 90:23)). Prey must come to drink, so lions hunt where the water is and kills cluster there. Test: kills by land hunters per hectare within 40 m of water twice those elsewhere, from 5 kills or more. This run: 119 kills (85 at the water); 5.8 times the rate per hectare at the water.
- [ ] Bare rings around water: waits for brains (Lange 1969 (J Range Manage 22:396); Andrew 1988 (Trends Ecol Evol 3:336)). Animals that must drink graze hardest near the water, leaving a ring of bare, trampled ground that thickens into grass farther out. Test: in dry months, grass within 40 m of water is 0.8 times that beyond 120 m or less, and grazing 1.5 times as hard. This run: grass 0.021 kg/m² near water, 0.015 far; grazing 10.2 times as hard near.
- [ ] Grazers gather on mounds: waits for brains (Mobæk et al. 2005 (J Zool 267:97); Davies et al. 2016 (Ecography 39:1)). The richer grass on termite mounds draws grazers, which feed there more than on the ground around. Test: grazing per m² on mounds 1.3 times that around them. This run: 0.79 times the grazing on mounds as around.


## Plants (cover, % of the land: year 1, middle, last year)

- grass: 0.0, 0.0, 0.0
- reed: 11.0, 11.0, 11.1
- shrub: 0.0, 0.0, 0.0
- oak: 0.0, 0.0, 0.0
- willow: 0.0, 0.0, 0.0
- acacia: 26.4, 27.6, 29.0
- fever_tree: 9.4, 7.7, 8.7
- red_oat_grass: 1.2, 1.3, 1.6
- star_grass: 0.2, 0.2, 0.2
- guinea_grass: 2.1, 3.4, 4.8
- wire_grass: 23.5, 22.8, 23.3
- salt_grass: 5.2, 4.8, 4.9
- sedge: 5.0, 5.0, 5.0
- papyrus: 0.4, 0.4, 0.4
- sodom_apple: 0.0, 0.0, 0.0
- leleshwa: 0.0, 0.0, 0.0
- croton: 2.9, 2.6, 3.1
- toothbrush_bush: 27.7, 20.9, 25.7
- raisin_bush: 5.0, 3.9, 4.0
- aloe: 0.3, 0.3, 0.3
- sansevieria: 0.3, 0.3, 0.4
- whistling_thorn: 0.2, 0.2, 0.2
- commiphora: 1.1, 0.6, 0.6
- candelabra: 20.7, 18.5, 18.6
- doum_palm: 2.2, 1.9, 2.0
- sycamore_fig: 3.5, 2.1, 2.0
- desert_date: 9.8, 9.1, 9.1

Termite mounds: 1.86 per ha. On the mounds against the ground their colonies forage, over the last year: nutrients given back 22.77 / 0.97 g N per m², grass 0.049 / 0.116 kg per m², its protein 8.4 / 9.0%, woody cover 87 / 78%, protein in leaves within browsing reach 18.8 / 16.3%

Seed carried by animals, on the last day: seed in dung against the seed the kind's own plants spread around them, share of a fully seeded cell, mean over the land (x 1000):
- acacia: 5.574 / 290.693
- desert_date: 1.471 / 91.270
- doum_palm: 0.140 / 20.174
- sycamore_fig: 0.114 / 19.935
- raisin_bush: 1.691 / 40.303

Hooves by water: within 20 m of drinking water against over 100 m from any, over the last year: ground-layer cover 53 / 44%, times each bit of ground was stepped on in a year 0.3 / 0.1

Dead wood lying on the land, kg per m² (t/ha is ten times that), mean and the cell with most: 0.63 / 3.2, 0.87 / 4.2, 0.71 / 4.7

Nutrients given back to the soil (dung, carcasses, ash), g N per m², mean and richest cell: 0.96 / 58.1, 2.09 / 151.5, 1.69 / 106.0

## Animals (on the land, mean; what the country around carries on ground this size)

- zebra: 0.4; 0.5
- wildebeest: 0.8; 0.9
- buffalo: 0.3; 0.3
- gazelle: 0.7; 0.7
- impala: 1.1; 1.0
- giraffe: 0.0; 0.1
- warthog: 0.3; 0.3
- elephant: 0.0; 0.1
- hippo: 0.0; 0.0
- lion: 0.0; 0.0
- leopard: 0.0; 0.0
- cheetah: 0.0; 0.0
- wild dog: 0.0; 0.0
- hyena: 0.1; 0.1
- jackal: 0.1; 0.1
- baboon: 0.5; 0.5
- vulture: 0.0; 0.0
- flamingo: 0.0; 0.0
- crocodile: 0.0; 0.0

## Arrivals, departures, births and deaths (whole run)

- baboon arrived: 1326
- baboon left: 1318
- baboon born: 1
- baboon died (killed by cheetah): 1
- baboon died (killed by hyena): 3
- baboon died (killed by jackal): 3
- baboon died (killed by leopard): 2
- buffalo arrived: 1479
- buffalo left: 1476
- buffalo born: 3
- buffalo died (killed by hyena): 4
- buffalo died (killed by lion): 2
- cheetah arrived: 31
- cheetah left: 36
- cheetah born: 5
- crocodile arrived: 4
- crocodile left: 4
- elephant arrived: 279
- elephant left: 280
- elephant born: 1
- gazelle arrived: 1095
- gazelle left: 1073
- gazelle born: 10
- gazelle died (killed by cheetah): 2
- gazelle died (killed by hyena): 26
- gazelle died (killed by jackal): 1
- gazelle died (killed by leopard): 2
- gazelle died (killed by lion): 1
- giraffe arrived: 125
- giraffe left: 124
- giraffe died (killed by hyena): 1
- hippo arrived: 34
- hippo left: 34
- hyena arrived: 861
- hyena left: 858
- hyena born: 4
- hyena died (starved): 1
- hyena died (thirst): 6
- impala arrived: 3194
- impala left: 3178
- impala born: 13
- impala died (killed by cheetah): 2
- impala died (killed by hyena): 17
- impala died (killed by jackal): 5
- impala died (killed by leopard): 1
- impala died (killed by lion): 4
- jackal arrived: 331
- jackal left: 336
- jackal born: 14
- jackal died (starved): 9
- leopard arrived: 76
- leopard left: 78
- leopard born: 2
- lion arrived: 146
- lion left: 149
- lion born: 3
- vulture arrived: 449
- vulture left: 449
- warthog arrived: 506
- warthog left: 514
- warthog born: 18
- warthog died (killed by hyena): 4
- warthog died (starved): 6
- wild dog arrived: 82
- wild dog left: 82
- wildebeest arrived: 3637
- wildebeest left: 3630
- wildebeest born: 15
- wildebeest died (killed by hyena): 15
- wildebeest died (killed by leopard): 3
- wildebeest died (killed by lion): 4
- zebra arrived: 1996
- zebra left: 1983
- zebra born: 3
- zebra died (killed by cheetah): 1
- zebra died (killed by hyena): 9
- zebra died (killed by leopard): 1
- zebra died (killed by lion): 3
- zebra died (killed by wild dog): 2

## Movement (hourly fixes, as collars take them; yardsticks for learned brains, not checks)

| species | km a day | hours moving | field |
|---|---|---|---|
| zebra | 0.7 | 24% |  |
| wildebeest | 0.5 | 22% |  |
| buffalo | 0.9 | 45% |  |
| gazelle | 0.5 | 13% |  |
| impala | 0.6 | 18% |  |
| giraffe | 0.7 | 34% | 20 to 22 % of hours moving (share of time walking, watched (Gitau et al. 2024)) |
| warthog | 0.3 | 12% |  |
| elephant | 1.1 | 49% | 8.7 to 11.2 km a day (median daily displacement from hourly GPS fixes, Etosha (Polansky et al. 2013)) |
| hippo | 0.7 | 38% |  |
| lion | 0.8 | 21% |  |
| leopard | 0.7 | 16% |  |
| cheetah | 0.6 | 14% |  |
| wild dog | 1.3 | 24% |  |
| hyena | 0.8 | 21% |  |
| jackal | 0.6 | 14% |  |
| baboon | 0.7 | 23% | 5 to 6 km a day (troop day range, Mpala, GPS on every member (Strandburg-Peshkin et al. 2017)) |
| vulture | 0.0 | 0% |  |
| crocodile | 0.0 | 0% |  |

## Events (whole run)

- animal_born: 60
- animal_died: 141
- animals_arrived: 1281
- animals_left: 1277
- drought_began: 23
- drought_ended: 23
- dust_storm: 416
- fire_arrived: 9
- flood: 70
- hunt: 416
- landslide: 63
- lightning_strike: 28
- quake: 1

## Weather

- rain 619 mm a year
- fire 1.4 ha a year (4.9% of the land)
