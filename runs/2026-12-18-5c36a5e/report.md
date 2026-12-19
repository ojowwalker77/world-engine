# Balance report

Seed 3, rift floor land, 30 ha, latitude 3. 20 years in 18.5 s (1.1 years a second).

## Warnings

None.

## Checks against the real world

- ok: rain: 91.6 % of the climate's yearly rain (real range 85 to 115). Source: the land's own climate; a long run of daily weather should give back its mean
- ok: drought: 21.4 % of days (real range 5 to 30). Source: McKee, Doesken & Kleist 1993 (standardized precipitation index): about 16% of the time is moderate drought or worse
- FAILS (known): lightning: 326 strikes per km² a year (real range 0 to 40). Source: LIS/OTD flash climatology (Cecil et al. 2014): East Africa away from Lake Victoria sees under ~40 flashes per km² a year, a quarter of them to ground; the wettest spot on Earth, Lake Maracaibo, 233 (Albrecht et al. 2016). Known: a storm sends 1 to 4 strikes whatever the size of the map; strikes should scale with area and the region's flash density
- ok: fire: 5.39 % of the land (real range 1 to 40). Source: Archibald et al. 2009 (Global Change Biology 15:613): southern African savannas with 400 to 900 mm of rain burn from a few percent up to about 40% a year
- ok: woody cover: 57.3 % of the land (real range 0 to 67.1). Source: Sankaran et al. 2005 (Nature 438:846): below 650 mm of rain, woody cover in African savannas is at most 0.14 × rain − 14.2 %
- ok: grass: 0.19 g dry matter per m² per mm (real range 0.10 to 1.50). Source: Deshmukh 1984 (J. Applied Ecology 21:651) and Le Houérou 1984 (J. Arid Environments 7:213): East and southern African grassland makes about 0.1 to 1.5 g/m² of grass per mm of rain
- FAILS (known): plant-eaters: 18.8 % of what the rain carries (real range 33 to 300). Source: Coe, Cumming & Phillipson 1976 (Oecologia 22:341): large plant-eater biomass in African savannas follows rain, log10 kg/km² = 1.685 log10 mm − 1.095. Known: only zebra and Grant's gazelle live here so far, a fifth of the plant-eater weight the rain carries (their shares in the species table add up to 0.2); the rest of the grazers and browsers are missing
- ok: animal budget: 0 animals (real range 0 to 0). Source: bookkeeping: every animal that comes or is born either is still here, left or died
- ok: food budget: 0 months (real range 0 to 0). Source: bookkeeping: a month's grazing can't pass the food on the land
- ok: life settles: 0 warnings (real range 0 to 0). Source: a world left alone should settle: kinds that belong keep their ground, none takes it all

## Plants (cover, % of the land: year 1, middle, last year)

- grass: 32.5, 33.8, 33.3
- reed: 11.8, 12.0, 11.7
- shrub: 2.2, 3.7, 3.2
- oak: 0.0, 0.0, 0.0
- willow: 0.0, 0.0, 0.0
- acacia: 38.1, 44.4, 45.0
- fever_tree: 8.8, 10.9, 10.8

## Animals (on the land, mean; what the country around carries on ground this size)

- zebra: 0.6; 0.7
- gazelle: 1.0; 1.0

## Arrivals, departures, births and deaths (whole run)

- gazelle arrived: 1581
- gazelle left: 1581
- zebra arrived: 2967
- zebra left: 2967

## Events (whole run)

- drought_began: 32
- drought_ended: 32
- dust_storm: 619
- fire_arrived: 12
- fire_started: 88
- flood: 40
- herd_arrived: 321
- herd_left: 321
- lightning_strike: 1928

## Weather

- rain 499 mm a year
- fire 1.6 ha a year (5.4% of the land)
