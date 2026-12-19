# Balance report

Seed 3, rift floor land, 30 ha, latitude 3. 20 years in 83.7 s (0.2 years a second).

## Warnings

- sodom_apple never takes hold: it grows wild here but never covers more than 0.01% of the land

## Checks against the real world

- ok: rain: 102 % of the climate's yearly rain (real range 85 to 115). Source: the land's own climate; a long run of daily weather should give back its mean
- ok: drought: 12.9 % of days (real range 5 to 30). Source: McKee, Doesken & Kleist 1993 (standardized precipitation index): about 16% of the time is moderate drought or worse
- ok: lightning: 5.24 strikes per km² a year (real range 0 to 40). Source: LIS/OTD flash climatology (Cecil et al. 2014): East Africa away from Lake Victoria sees under ~40 flashes per km² a year, a quarter of them to ground; the wettest spot on Earth, Lake Maracaibo, 233 (Albrecht et al. 2016)
- ok: fire: 2.39 % of the land (real range 1 to 40). Source: Archibald et al. 2009 (Global Change Biology 15:613): southern African savannas with 400 to 900 mm of rain burn from a few percent up to about 40% a year
- ok: termite mounds: 15.8 % more (real range 0 to 60). Source: Pringle et al. 2010 (PLoS Biology 8:e1000377): at Mpala, Kenya, mound soils hold 70% more nitrogen and 84% more phosphorus than the soil off them, and tree leaves within 5 m of a mound 19% more nitrogen
- ok: woody cover: 59.4 % of rain-fed ground (real range 0 to 67.1). Source: Sankaran et al. 2005 (Nature 438:846): below 650 mm of rain, woody cover in African savannas is at most 0.14 × rain − 14.2 %; sites where trees reach groundwater, riparian or flooded ground were left out, since there the rain does not set the water
- ok: grass: 0.17 g dry matter per m² per mm (real range 0.10 to 1.50). Source: Deshmukh 1984 (J. Applied Ecology 21:651) and Le Houérou 1984 (J. Arid Environments 7:213): East and southern African grassland makes about 0.1 to 1.5 g/m² of grass per mm of rain
- ok: plant-eaters: 87.6 % of what the rain carries (real range 33 to 300). Source: Coe, Cumming & Phillipson 1976 (Oecologia 22:341): large plant-eater biomass in African savannas follows rain, log10 kg/km² = 1.685 log10 mm − 1.095
- ok: animal budget: 0 animals (real range 0 to 0). Source: bookkeeping: every animal that comes or is born either is still here, left or died
- ok: food budget: 0 months (real range 0 to 0). Source: bookkeeping: a month's grazing can't pass the food on the land
- FAILS (known): life settles: 1 warnings (real range 0 to 0). Source: a world left alone should settle: kinds that belong keep their ground, none takes it all. Known: the rift's plants wait on animals: sodom apple only takes bare, trampled ground and sycamore figs need birds, bats and monkeys to carry their seed along the river (trampling and seed carrying are next)

## Things nobody wrote

Patterns real savannas show that no rule here writes directly. A tick needs the detector to fire and no rule to produce it.

1 of 11 emerged; 4 not yet; 0 can't tell; 3 written in; 3 wait for brains

### Now (land and plant loops)

- [x] Fire leaves a patchwork: emerged (Parr & Andersen 2006 (Conserv Biol 20:1610); Laris 2002 (Hum Ecol 30:155)). Fires burn some ground and miss the rest, so the land is a quilt of fresh scars, older burns and ground that has not burned in a long time. Test: three fire ages (burned in the last 3 years, burned earlier, never burned) each on 5% of the land or more, from 5 or more separate scars. This run: 9% burned in the last 3 years, 27% earlier, 64% never; 443 separate scars.
- [ ] Wet years feed next year's fires: not yet (van Wilgen et al. 2004 (Conserv Biol 18:1533); Archibald et al. 2009 (Glob Change Biol 15:613)). A wet year grows tall grass; it cures in the dry season and the year after burns more. Test: correlation of a year's rain with the next year's burned area of 0.4 or more, over 8 or more years. This run: r = -0.37 over 19 pairs of years, 14.1 ha burned in all.
- [ ] Grazers make firebreaks: not yet (Archibald et al. 2005 (Ecol Appl 15:96); Waldram et al. 2008 (Ecosystems 11:101)). Where animals keep the grass short there is little to burn, so fire skips the heavily grazed ground. Test: the hardest-grazed quarter of rain-fed grassland burns at most 0.7 times as often as the lightest-grazed quarter. This run: hardest-grazed quarter burns 0.2% of years, lightest 0.1%.
- [ ] Grazing lawns: not yet (McNaughton 1984 (Am Nat 124:863); Hempson et al. 2015 (Science 350:1056)). Patches grazed again and again stay short, green and rich, and the animals keep coming back to them year after year. Test: the hardest-grazed tenth of grassland (second half of the run) is 0.8 times as tall as the rest or less, 1.1 times as rich in protein or more, and 30% of it is the same ground as the year before. This run: 0.98 times as tall, 1.05 times the protein, 9% the same ground as the year before.
- [ ] Bushes thicken under heavy grazing: not yet (Roques, O'Connor & Watkinson 2001 (J Appl Ecol 38:268); van Auken 2009 (J Environ Manage 90:2931)). Hard grazing thins the grass: less competition for woody seedlings and less fuel to burn them back, so bushes close in. Test: woody cover on the hardest-grazed quarter of rain-fed ground gains 3 points or more over the lightest-grazed quarter during the run. This run: woody cover -9.7 points on the hardest-grazed quarter, -9.6 on the lightest.
- [ ] Trees come up in fire-free gaps: written in (Higgins, Bond & Trollope 2000 (J Ecol 88:213)). Young trees only grow out of the flames' reach where fire leaves them alone for some years. Test: ground that gained a tenth of tree cover is 1.2 times as likely as the land as a whole to have never burned. This run: 408 cells gained trees; 93% of them never burned, against 64% of the land. Written in by: fire burns back any tree younger than its kind's fire_escape_years (plants.rs, Traits::fire_escape_years), so trees gaining where fire stays away follows from that one rule.
- [ ] Termite mounds are fertile islands: written in (Pringle et al. 2010 (PLoS Biol 8:e1000377); Sileshi et al. 2010 (Agric Ecosyst Environ 135:16)). Termites carry nitrogen home, so the mounds grow greener, richer plants than the ground around. Test: 1.3 times the given-back nitrogen on mounds as around them. This run: 29.03 g N/m² on mounds, 0.96 around. Written in by: termites carry what they forage home to the mound's soil (fields.rs, termites_month).

### Waits for brains (animals choosing)

- [ ] Herds form: written in (Hamilton 1971 (J Theor Biol 31:295); Fryxell et al. 2007 (Nature 449:1041)). Animals bunch together because each is safer near others, with no rule telling them to. Test: none yet: needs animals that move on their own. This run: every animal comes onto the land in a group and moves with it. Written in by: the stand-in group rule: animals arrive and move as groups (animals/mod.rs, Group); no animal chooses to join.
- [ ] Waterholes are dangerous: waits for brains (Hopcraft, Sinclair & Packer 2005 (J Anim Ecol 74:559); Valeix et al. 2009 (Ecology 90:23)). Prey must come to drink, so lions hunt where the water is and kills cluster there. Test: kills by land hunters per hectare within 40 m of water twice those elsewhere, from 5 kills or more. This run: 121 kills (82 at the water); 4.9 times the rate per hectare at the water.
- [ ] Bare rings around water: waits for brains (Lange 1969 (J Range Manage 22:396); Andrew 1988 (Trends Ecol Evol 3:336)). Animals that must drink graze hardest near the water, leaving a ring of bare, trampled ground that thickens into grass farther out. Test: in dry months, grass within 40 m of water is 0.8 times that beyond 120 m or less, and grazing 1.5 times as hard. This run: grass 0.025 kg/m² near water, 0.021 far; grazing 6.6 times as hard near.
- [ ] Grazers gather on mounds: waits for brains (Mobæk et al. 2005 (J Zool 267:97); Davies et al. 2016 (Ecography 39:1)). The richer grass on termite mounds draws grazers, which feed there more than on the ground around. Test: grazing per m² on mounds 1.3 times that around them. This run: 0.82 times the grazing on mounds as around.


## Plants (cover, % of the land: year 1, middle, last year)

- grass: 0.0, 0.0, 0.0
- reed: 10.9, 6.8, 6.1
- shrub: 0.0, 0.0, 0.0
- oak: 0.0, 0.0, 0.0
- willow: 0.0, 0.0, 0.0
- acacia: 28.6, 28.8, 29.0
- fever_tree: 9.4, 9.5, 8.7
- red_oat_grass: 0.7, 0.7, 0.7
- star_grass: 0.2, 0.2, 0.2
- guinea_grass: 1.6, 2.3, 3.1
- wire_grass: 23.1, 23.0, 22.9
- salt_grass: 5.0, 4.4, 4.3
- sedge: 4.8, 4.6, 4.7
- papyrus: 0.4, 0.2, 0.1
- sodom_apple: 0.0, 0.0, 0.0
- leleshwa: 0.0, 0.0, 0.0
- croton: 2.6, 2.8, 2.4
- toothbrush_bush: 28.0, 29.3, 26.4
- raisin_bush: 4.7, 4.3, 3.3
- aloe: 0.3, 0.3, 0.4
- sansevieria: 0.3, 0.4, 0.5
- whistling_thorn: 0.2, 0.2, 0.2
- commiphora: 1.2, 1.1, 0.7
- candelabra: 20.2, 19.1, 17.8
- doum_palm: 2.2, 2.3, 2.2
- sycamore_fig: 2.2, 2.2, 1.6
- desert_date: 9.1, 9.2, 8.6

Termite mounds: 1.86 per ha. On the mounds against the ground their colonies forage, over the last year: nutrients given back 28.87 / 0.99 g N per m², grass 0.058 / 0.056 kg per m², its protein 6.6 / 7.5%, woody cover 85 / 76%, protein in leaves within browsing reach 18.9 / 16.4%

Dead wood lying on the land, kg per m² (t/ha is ten times that), mean and the cell with most: 0.62 / 3.2, 0.55 / 4.3, 0.76 / 4.9

Nutrients given back to the soil (dung, carcasses, ash), g N per m², mean and richest cell: 0.99 / 55.7, 1.52 / 115.9, 1.91 / 114.6

## Animals (on the land, mean; what the country around carries on ground this size)

- zebra: 0.4; 0.5
- wildebeest: 0.9; 0.9
- buffalo: 0.3; 0.3
- gazelle: 0.6; 0.7
- impala: 0.9; 1.0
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

- baboon arrived: 2042
- baboon left: 2027
- baboon born: 4
- baboon died (killed by hyena): 7
- baboon died (killed by jackal): 9
- baboon died (killed by leopard): 3
- buffalo arrived: 1222
- buffalo left: 1217
- buffalo died (killed by hyena): 3
- buffalo died (killed by lion): 1
- buffalo died (killed by wild dog): 1
- cheetah arrived: 12
- cheetah left: 12
- crocodile arrived: 5
- crocodile left: 5
- elephant arrived: 425
- elephant left: 425
- gazelle arrived: 884
- gazelle left: 884
- gazelle born: 8
- gazelle died (killed by hyena): 4
- gazelle died (killed by jackal): 3
- gazelle died (killed by leopard): 1
- giraffe arrived: 135
- giraffe left: 135
- hippo arrived: 28
- hippo left: 28
- hyena arrived: 843
- hyena left: 846
- hyena born: 4
- hyena died (thirst): 1
- impala arrived: 2465
- impala left: 2432
- impala born: 10
- impala died (killed by cheetah): 2
- impala died (killed by hyena): 24
- impala died (killed by jackal): 6
- impala died (killed by lion): 7
- impala died (killed by wild dog): 4
- jackal arrived: 347
- jackal left: 350
- jackal born: 8
- jackal died (starved): 5
- leopard arrived: 70
- leopard left: 70
- lion arrived: 198
- lion left: 202
- lion born: 4
- vulture arrived: 336
- vulture left: 336
- warthog arrived: 424
- warthog left: 406
- warthog born: 5
- warthog died (killed by hyena): 17
- warthog died (killed by jackal): 1
- warthog died (killed by leopard): 3
- warthog died (killed by lion): 2
- wild dog arrived: 67
- wild dog left: 77
- wild dog born: 10
- wildebeest arrived: 3929
- wildebeest left: 3931
- wildebeest born: 12
- wildebeest died (killed by hyena): 7
- wildebeest died (killed by leopard): 2
- wildebeest died (killed by lion): 1
- zebra arrived: 1946
- zebra left: 1936
- zebra born: 3
- zebra died (killed by hyena): 9
- zebra died (killed by leopard): 1
- zebra died (killed by lion): 3

## Events (whole run)

- animal_born: 45
- animal_died: 127
- animals_arrived: 1247
- animals_left: 1245
- ash_fall: 1
- drought_began: 28
- drought_ended: 28
- dust_storm: 437
- fire_arrived: 9
- fire_started: 1
- flood: 61
- hunt: 373
- landslide: 10
- lightning_strike: 31
- quake: 2

## Weather

- rain 557 mm a year
- fire 0.7 ha a year (2.4% of the land)
