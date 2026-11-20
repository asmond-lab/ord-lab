# Observation feature list (pinned 2026-11-15)

Source: `FeatureSchema::v28()` in `crates/or-ordr-learn/src/linear.rs` (frozen v28 oracle names from
`data/learner_v28.json` + Rust interaction terms + the appended `fuse_output:*` / `select_wisp:*` / `research:*` / `fuse:*` / `action:kind:*` / `alchemy:*` / `state:*` / `tree:*` tail).

- Count: **1088** (`FEATURE_WIDTH`)
- Fingerprint: `0b111cf0a056060a4d716e4bcdf10b23c2c3fcfa63246f75394b93183a25674b` (`FeatureSchema::fingerprint()`, sha256 of the python `json.dumps(list(names))` form)
- Pinned by `crates/or-ordr-learn/tests/learning_contract.rs::the_observation_feature_list_is_pinned`.
- Regenerate: `cargo test -p or-ordr-learn --test learning_contract -- --ignored --nocapture dump_observation_feature_list`

Any change to this list is a learning-contract change: update this file, the pin and the width together,
and re-audit every new name for observation leaks (hidden state the player cannot see in-game).

Families by prefix: action 647, state 333, obs 31, interaction 19, select_wisp 12, fuse 9, fuse_output 7, trait 5,
reroll 4, tree 4, quest_swap 3, spatial 3, alchemy 2, deprecated 2, gamble_h06D 2, research 2, navi_ppo 1, recycle 1, wildcard 1.

## Open audit items (not changed in FOUNDATION; for the DeepSeek/OmO handoff)

- `interaction:*` (19) and `fuse_output:*` (7) are hand-designed feature crosses / derived values
  (e.g. `fuse_output:strength`, `fuse_output:potential`, `interaction:boss:advance`). They are not a policy and
  carry no reward, but they encode designer priors about what matters. Decide whether to keep them as
  representation or drop them in favour of raw observations; either way, each must be shown to be computable
  from what a player can see (no hidden RNG, no future spawn info).
- `state:*` and `obs:*` names must each be checked for hidden-state leaks against the map (`war3map.j`) UI
  surface. Not audited in this pass.

## Full list (index, name)

| idx | name |
|---:|---|| 0 | `state:round` |
| 1 | `state:gold` |
| 2 | `state:wood` |
| 3 | `state:deaths` |
| 4 | `state:army_size` |
| 5 | `state:stock_supply` |
| 6 | `state:select_wisps` |
| 7 | `state:wood_stock` |
| 8 | `state:rare_left` |
| 9 | `state:line_count` |
| 10 | `state:line_pressure` |
| 11 | `state:line_over_cap` |
| 12 | `state:line_near_cap` |
| 13 | `state:round_phase_late` |
| 14 | `state:round_phase_end` |
| 15 | `state:deaths_ratio` |
| 16 | `state:army_deficit` |
| 17 | `state:graduated` |
| 18 | `state:have_r00h` |
| 19 | `state:fusions_total` |
| 20 | `state:high_made` |
| 21 | `state:upgrade:R000` |
| 22 | `state:upgrade:R001` |
| 23 | `state:upgrade:R002` |
| 24 | `state:upgrade:R003` |
| 25 | `state:upgrade:R004` |
| 26 | `state:upgrade:R005` |
| 27 | `state:upgrade:R006` |
| 28 | `state:upgrade:R008` |
| 29 | `state:upgrade:R00C` |
| 30 | `state:upgrade:R00D` |
| 31 | `state:upgrade:R00E` |
| 32 | `state:upgrade:R019` |
| 33 | `state:upgrade:R01J` |
| 34 | `state:upgrade:R01T` |
| 35 | `state:upgrade:R01U` |
| 36 | `state:upgrade:R01V` |
| 37 | `state:upgrade:R01X` |
| 38 | `state:upgrade:R01Y` |
| 39 | `state:upgrade:R01Z` |
| 40 | `state:upgrade:R020` |
| 41 | `state:upgrade:R022` |
| 42 | `state:upgrade:R023` |
| 43 | `state:upgrade:R02B` |
| 44 | `state:upgrade:R02J` |
| 45 | `state:upgrade:R02Q` |
| 46 | `state:upgrade:R02S` |
| 47 | `state:upgrade:R02V` |
| 48 | `state:upgrade:R02W` |
| 49 | `state:unit:H05N` |
| 50 | `state:unit:H08U` |
| 51 | `state:unit:H08V` |
| 52 | `state:unit:H08W` |
| 53 | `state:unit:H08X` |
| 54 | `state:unit:H08Y` |
| 55 | `state:unit:H08Z` |
| 56 | `state:unit:H090` |
| 57 | `state:unit:H091` |
| 58 | `state:unit:H092` |
| 59 | `state:unit:H094` |
| 60 | `state:unit:H095` |
| 61 | `state:unit:H096` |
| 62 | `state:unit:H097` |
| 63 | `state:unit:H098` |
| 64 | `state:unit:H099` |
| 65 | `state:unit:H09A` |
| 66 | `state:unit:H09B` |
| 67 | `state:unit:H09E` |
| 68 | `state:unit:H09F` |
| 69 | `state:unit:H09H` |
| 70 | `state:unit:H09I` |
| 71 | `state:unit:H0AA` |
| 72 | `state:unit:H0B2` |
| 73 | `state:unit:H0B4` |
| 74 | `state:unit:H0B5` |
| 75 | `state:unit:H0BD` |
| 76 | `state:unit:H0BL` |
| 77 | `state:unit:H0BX` |
| 78 | `state:unit:H0CO` |
| 79 | `state:unit:h001` |
| 80 | `state:unit:h002` |
| 81 | `state:unit:h003` |
| 82 | `state:unit:h004` |
| 83 | `state:unit:h005` |
| 84 | `state:unit:h006` |
| 85 | `state:unit:h007` |
| 86 | `state:unit:h008` |
| 87 | `state:unit:h009` |
| 88 | `state:unit:h00A` |
| 89 | `state:unit:h00B` |
| 90 | `state:unit:h00C` |
| 91 | `state:unit:h00D` |
| 92 | `state:unit:h00E` |
| 93 | `state:unit:h00F` |
| 94 | `state:unit:h00G` |
| 95 | `state:unit:h00H` |
| 96 | `state:unit:h00I` |
| 97 | `state:unit:h00J` |
| 98 | `state:unit:h00K` |
| 99 | `state:unit:h00L` |
| 100 | `state:unit:h00M` |
| 101 | `state:unit:h00N` |
| 102 | `state:unit:h00O` |
| 103 | `state:unit:h00P` |
| 104 | `state:unit:h00Q` |
| 105 | `state:unit:h00R` |
| 106 | `state:unit:h00S` |
| 107 | `state:unit:h00T` |
| 108 | `state:unit:h00U` |
| 109 | `state:unit:h00V` |
| 110 | `state:unit:h00W` |
| 111 | `state:unit:h00X` |
| 112 | `state:unit:h00Y` |
| 113 | `state:unit:h00Z` |
| 114 | `state:unit:h010` |
| 115 | `state:unit:h011` |
| 116 | `state:unit:h012` |
| 117 | `state:unit:h013` |
| 118 | `state:unit:h014` |
| 119 | `state:unit:h015` |
| 120 | `state:unit:h016` |
| 121 | `state:unit:h017` |
| 122 | `state:unit:h018` |
| 123 | `state:unit:h019` |
| 124 | `state:unit:h01A` |
| 125 | `state:unit:h01B` |
| 126 | `state:unit:h01C` |
| 127 | `state:unit:h01D` |
| 128 | `state:unit:h01E` |
| 129 | `state:unit:h01F` |
| 130 | `state:unit:h01G` |
| 131 | `state:unit:h01H` |
| 132 | `state:unit:h01I` |
| 133 | `state:unit:h01J` |
| 134 | `state:unit:h01K` |
| 135 | `state:unit:h01L` |
| 136 | `state:unit:h01M` |
| 137 | `state:unit:h01N` |
| 138 | `state:unit:h01O` |
| 139 | `state:unit:h01P` |
| 140 | `state:unit:h01Q` |
| 141 | `state:unit:h01R` |
| 142 | `state:unit:h01S` |
| 143 | `state:unit:h01T` |
| 144 | `state:unit:h01U` |
| 145 | `state:unit:h01V` |
| 146 | `state:unit:h01W` |
| 147 | `state:unit:h01X` |
| 148 | `state:unit:h01Y` |
| 149 | `state:unit:h01Z` |
| 150 | `state:unit:h020` |
| 151 | `state:unit:h021` |
| 152 | `state:unit:h022` |
| 153 | `state:unit:h023` |
| 154 | `state:unit:h024` |
| 155 | `state:unit:h025` |
| 156 | `state:unit:h026` |
| 157 | `state:unit:h027` |
| 158 | `state:unit:h028` |
| 159 | `state:unit:h029` |
| 160 | `state:unit:h02A` |
| 161 | `state:unit:h02B` |
| 162 | `state:unit:h02C` |
| 163 | `state:unit:h02D` |
| 164 | `state:unit:h02E` |
| 165 | `state:unit:h02F` |
| 166 | `state:unit:h02G` |
| 167 | `state:unit:h02H` |
| 168 | `state:unit:h02I` |
| 169 | `state:unit:h02J` |
| 170 | `state:unit:h02K` |
| 171 | `state:unit:h02L` |
| 172 | `state:unit:h02M` |
| 173 | `state:unit:h02N` |
| 174 | `state:unit:h02O` |
| 175 | `state:unit:h02P` |
| 176 | `state:unit:h02Q` |
| 177 | `state:unit:h02R` |
| 178 | `state:unit:h02S` |
| 179 | `state:unit:h02T` |
| 180 | `state:unit:h02U` |
| 181 | `state:unit:h02V` |
| 182 | `state:unit:h02W` |
| 183 | `state:unit:h02X` |
| 184 | `state:unit:h02Y` |
| 185 | `state:unit:h02Z` |
| 186 | `state:unit:h030` |
| 187 | `state:unit:h031` |
| 188 | `state:unit:h032` |
| 189 | `state:unit:h033` |
| 190 | `state:unit:h034` |
| 191 | `state:unit:h035` |
| 192 | `state:unit:h036` |
| 193 | `state:unit:h037` |
| 194 | `state:unit:h038` |
| 195 | `state:unit:h039` |
| 196 | `state:unit:h03A` |
| 197 | `state:unit:h03B` |
| 198 | `state:unit:h03C` |
| 199 | `state:unit:h03E` |
| 200 | `state:unit:h03F` |
| 201 | `state:unit:h03G` |
| 202 | `state:unit:h03H` |
| 203 | `state:unit:h03I` |
| 204 | `state:unit:h03J` |
| 205 | `state:unit:h03K` |
| 206 | `state:unit:h03L` |
| 207 | `state:unit:h03M` |
| 208 | `state:unit:h03N` |
| 209 | `state:unit:h03O` |
| 210 | `state:unit:h03P` |
| 211 | `state:unit:h03Q` |
| 212 | `state:unit:h03R` |
| 213 | `state:unit:h03S` |
| 214 | `state:unit:h03T` |
| 215 | `state:unit:h03U` |
| 216 | `state:unit:h03V` |
| 217 | `state:unit:h03W` |
| 218 | `state:unit:h03X` |
| 219 | `state:unit:h03Y` |
| 220 | `state:unit:h03Z` |
| 221 | `state:unit:h040` |
| 222 | `state:unit:h041` |
| 223 | `state:unit:h042` |
| 224 | `state:unit:h043` |
| 225 | `state:unit:h044` |
| 226 | `state:unit:h045` |
| 227 | `state:unit:h046` |
| 228 | `state:unit:h047` |
| 229 | `state:unit:h048` |
| 230 | `state:unit:h049` |
| 231 | `state:unit:h04A` |
| 232 | `state:unit:h04B` |
| 233 | `state:unit:h04C` |
| 234 | `state:unit:h04D` |
| 235 | `state:unit:h04E` |
| 236 | `state:unit:h04F` |
| 237 | `state:unit:h04G` |
| 238 | `state:unit:h04H` |
| 239 | `state:unit:h04J` |
| 240 | `state:unit:h04P` |
| 241 | `state:unit:h04Q` |
| 242 | `state:unit:h04S` |
| 243 | `state:unit:h04U` |
| 244 | `state:unit:h055` |
| 245 | `state:unit:h057` |
| 246 | `state:unit:h058` |
| 247 | `state:unit:h059` |
| 248 | `state:unit:h05A` |
| 249 | `state:unit:h05B` |
| 250 | `state:unit:h05C` |
| 251 | `state:unit:h05E` |
| 252 | `state:unit:h05F` |
| 253 | `state:unit:h05I` |
| 254 | `state:unit:h05K` |
| 255 | `state:unit:h05L` |
| 256 | `state:unit:h05S` |
| 257 | `state:unit:h05V` |
| 258 | `state:unit:h05W` |
| 259 | `state:unit:h05X` |
| 260 | `state:unit:h05Y` |
| 261 | `state:unit:h060` |
| 262 | `state:unit:h065` |
| 263 | `state:unit:h06A` |
| 264 | `state:unit:h06G` |
| 265 | `state:unit:h06T` |
| 266 | `state:unit:h06U` |
| 267 | `state:unit:h06V` |
| 268 | `state:unit:h06W` |
| 269 | `state:unit:h06X` |
| 270 | `state:unit:h06Y` |
| 271 | `state:unit:h06Z` |
| 272 | `state:unit:h070` |
| 273 | `state:unit:h071` |
| 274 | `state:unit:h072` |
| 275 | `state:unit:h073` |
| 276 | `state:unit:h07I` |
| 277 | `state:unit:h07L` |
| 278 | `state:unit:h07M` |
| 279 | `state:unit:h07N` |
| 280 | `state:unit:h081` |
| 281 | `state:unit:h083` |
| 282 | `state:unit:h084` |
| 283 | `state:unit:h087` |
| 284 | `state:unit:h08I` |
| 285 | `state:unit:h08M` |
| 286 | `state:unit:h08R` |
| 287 | `state:unit:h08S` |
| 288 | `state:unit:h09K` |
| 289 | `state:unit:h09L` |
| 290 | `state:unit:h09M` |
| 291 | `state:unit:h09N` |
| 292 | `state:unit:h09R` |
| 293 | `state:unit:h09V` |
| 294 | `state:unit:h09W` |
| 295 | `state:unit:h09X` |
| 296 | `state:unit:h09Z` |
| 297 | `state:unit:h0A2` |
| 298 | `state:unit:h0A6` |
| 299 | `state:unit:h0AC` |
| 300 | `state:unit:h0AH` |
| 301 | `state:unit:h0AI` |
| 302 | `state:unit:h0AN` |
| 303 | `state:unit:h0BC` |
| 304 | `state:unit:h0BF` |
| 305 | `state:unit:h0C2` |
| 306 | `state:unit:h0CC` |
| 307 | `state:unit:h0CI` |
| 308 | `state:unit:h0CJ` |
| 309 | `state:unit:h0CK` |
| 310 | `state:unit:h0CM` |
| 311 | `action:kind:noop` |
| 312 | `action:kind:advance` |
| 313 | `action:kind:buy_supply` |
| 314 | `action:kind:isekai_gamble` |
| 315 | `action:kind:select_wisp` |
| 316 | `action:kind:gamble_h06B` |
| 317 | `action:kind:gamble_h06C` |
| 318 | `action:kind:gamble_h06D` |
| 319 | `action:kind:gamble_h069` |
| 320 | `action:kind:sell_ship` |
| 321 | `action:kind:buy_wood` |
| 322 | `action:kind:buy_rare` |
| 323 | `action:kind:buy_h0az` |
| 324 | `action:kind:buy_h06f` |
| 325 | `action:kind:search` |
| 326 | `action:kind:dig` |
| 327 | `action:kind:fuse` |
| 328 | `action:kind:research` |
| 329 | `action:hidden:admiral` |
| 330 | `action:hidden:alabasta` |
| 331 | `action:hidden:bell` |
| 332 | `action:hidden:creep1` |
| 333 | `action:hidden:creep2` |
| 334 | `action:hidden:creep3` |
| 335 | `action:hidden:door` |
| 336 | `action:hidden:dressrosa` |
| 337 | `action:hidden:ghosts` |
| 338 | `action:hidden:seaking` |
| 339 | `action:research:R000` |
| 340 | `action:research:R002` |
| 341 | `action:research:R003` |
| 342 | `action:research:R004` |
| 343 | `action:research:R007` |
| 344 | `action:research:R008` |
| 345 | `action:research:R00E` |
| 346 | `action:research:R00F` |
| 347 | `action:research:R00X` |
| 348 | `action:research:R013` |
| 349 | `action:research:R014` |
| 350 | `action:research:R015` |
| 351 | `action:research:R016` |
| 352 | `action:research:R019` |
| 353 | `action:research:R01V` |
| 354 | `action:research:R02C` |
| 355 | `action:research:R02O` |
| 356 | `action:research:R032` |
| 357 | `action:cost_gold` |
| 358 | `action:cost_wood` |
| 359 | `action:net_units` |
| 360 | `action:grows_army` |
| 361 | `action:ing_need_sum` |
| 362 | `action:ing_have_sum` |
| 363 | `action:ing_deficit_sum` |
| 364 | `action:ing_min_ratio` |
| 365 | `action:ing_ready` |
| 366 | `action:out_sum` |
| 367 | `action:out_strength_log` |
| 368 | `action:fuse_quota_hit` |
| 369 | `action:need:H05N` |
| 370 | `action:need:H08U` |
| 371 | `action:need:H08V` |
| 372 | `action:need:H08W` |
| 373 | `action:need:H08X` |
| 374 | `action:need:H08Y` |
| 375 | `action:need:H08Z` |
| 376 | `action:need:H090` |
| 377 | `action:need:H091` |
| 378 | `action:need:H092` |
| 379 | `action:need:H094` |
| 380 | `action:need:H095` |
| 381 | `action:need:H096` |
| 382 | `action:need:H097` |
| 383 | `action:need:H098` |
| 384 | `action:need:H099` |
| 385 | `action:need:H09A` |
| 386 | `action:need:H09B` |
| 387 | `action:need:H09E` |
| 388 | `action:need:H09F` |
| 389 | `action:need:H09H` |
| 390 | `action:need:H09I` |
| 391 | `action:need:H0AA` |
| 392 | `action:need:H0B2` |
| 393 | `action:need:H0B4` |
| 394 | `action:need:H0B5` |
| 395 | `action:need:H0BD` |
| 396 | `action:need:H0BL` |
| 397 | `action:need:H0BX` |
| 398 | `action:need:H0CO` |
| 399 | `action:need:h001` |
| 400 | `action:need:h002` |
| 401 | `action:need:h003` |
| 402 | `action:need:h004` |
| 403 | `action:need:h005` |
| 404 | `action:need:h006` |
| 405 | `action:need:h007` |
| 406 | `action:need:h008` |
| 407 | `action:need:h009` |
| 408 | `action:need:h00A` |
| 409 | `action:need:h00B` |
| 410 | `action:need:h00C` |
| 411 | `action:need:h00D` |
| 412 | `action:need:h00E` |
| 413 | `action:need:h00F` |
| 414 | `action:need:h00G` |
| 415 | `action:need:h00H` |
| 416 | `action:need:h00I` |
| 417 | `action:need:h00J` |
| 418 | `action:need:h00K` |
| 419 | `action:need:h00L` |
| 420 | `action:need:h00M` |
| 421 | `action:need:h00N` |
| 422 | `action:need:h00O` |
| 423 | `action:need:h00P` |
| 424 | `action:need:h00Q` |
| 425 | `action:need:h00R` |
| 426 | `action:need:h00S` |
| 427 | `action:need:h00T` |
| 428 | `action:need:h00U` |
| 429 | `action:need:h00V` |
| 430 | `action:need:h00W` |
| 431 | `action:need:h00X` |
| 432 | `action:need:h00Y` |
| 433 | `action:need:h00Z` |
| 434 | `action:need:h010` |
| 435 | `action:need:h011` |
| 436 | `action:need:h012` |
| 437 | `action:need:h013` |
| 438 | `action:need:h014` |
| 439 | `action:need:h015` |
| 440 | `action:need:h016` |
| 441 | `action:need:h017` |
| 442 | `action:need:h018` |
| 443 | `action:need:h019` |
| 444 | `action:need:h01A` |
| 445 | `action:need:h01B` |
| 446 | `action:need:h01C` |
| 447 | `action:need:h01D` |
| 448 | `action:need:h01E` |
| 449 | `action:need:h01F` |
| 450 | `action:need:h01G` |
| 451 | `action:need:h01H` |
| 452 | `action:need:h01I` |
| 453 | `action:need:h01J` |
| 454 | `action:need:h01K` |
| 455 | `action:need:h01L` |
| 456 | `action:need:h01M` |
| 457 | `action:need:h01N` |
| 458 | `action:need:h01O` |
| 459 | `action:need:h01P` |
| 460 | `action:need:h01Q` |
| 461 | `action:need:h01R` |
| 462 | `action:need:h01S` |
| 463 | `action:need:h01T` |
| 464 | `action:need:h01U` |
| 465 | `action:need:h01V` |
| 466 | `action:need:h01W` |
| 467 | `action:need:h01X` |
| 468 | `action:need:h01Y` |
| 469 | `action:need:h01Z` |
| 470 | `action:need:h020` |
| 471 | `action:need:h021` |
| 472 | `action:need:h022` |
| 473 | `action:need:h023` |
| 474 | `action:need:h024` |
| 475 | `action:need:h025` |
| 476 | `action:need:h026` |
| 477 | `action:need:h027` |
| 478 | `action:need:h028` |
| 479 | `action:need:h029` |
| 480 | `action:need:h02A` |
| 481 | `action:need:h02B` |
| 482 | `action:need:h02C` |
| 483 | `action:need:h02D` |
| 484 | `action:need:h02E` |
| 485 | `action:need:h02F` |
| 486 | `action:need:h02G` |
| 487 | `action:need:h02H` |
| 488 | `action:need:h02I` |
| 489 | `action:need:h02J` |
| 490 | `action:need:h02K` |
| 491 | `action:need:h02L` |
| 492 | `action:need:h02M` |
| 493 | `action:need:h02N` |
| 494 | `action:need:h02O` |
| 495 | `action:need:h02P` |
| 496 | `action:need:h02Q` |
| 497 | `action:need:h02R` |
| 498 | `action:need:h02S` |
| 499 | `action:need:h02T` |
| 500 | `action:need:h02U` |
| 501 | `action:need:h02V` |
| 502 | `action:need:h02W` |
| 503 | `action:need:h02X` |
| 504 | `action:need:h02Y` |
| 505 | `action:need:h02Z` |
| 506 | `action:need:h030` |
| 507 | `action:need:h031` |
| 508 | `action:need:h032` |
| 509 | `action:need:h033` |
| 510 | `action:need:h034` |
| 511 | `action:need:h035` |
| 512 | `action:need:h036` |
| 513 | `action:need:h037` |
| 514 | `action:need:h038` |
| 515 | `action:need:h039` |
| 516 | `action:need:h03A` |
| 517 | `action:need:h03B` |
| 518 | `action:need:h03C` |
| 519 | `action:need:h03E` |
| 520 | `action:need:h03F` |
| 521 | `action:need:h03G` |
| 522 | `action:need:h03H` |
| 523 | `action:need:h03I` |
| 524 | `action:need:h03J` |
| 525 | `action:need:h03K` |
| 526 | `action:need:h03L` |
| 527 | `action:need:h03M` |
| 528 | `action:need:h03N` |
| 529 | `action:need:h03O` |
| 530 | `action:need:h03P` |
| 531 | `action:need:h03Q` |
| 532 | `action:need:h03R` |
| 533 | `action:need:h03S` |
| 534 | `action:need:h03T` |
| 535 | `action:need:h03U` |
| 536 | `action:need:h03V` |
| 537 | `action:need:h03W` |
| 538 | `action:need:h03X` |
| 539 | `action:need:h03Y` |
| 540 | `action:need:h03Z` |
| 541 | `action:need:h040` |
| 542 | `action:need:h041` |
| 543 | `action:need:h042` |
| 544 | `action:need:h043` |
| 545 | `action:need:h044` |
| 546 | `action:need:h045` |
| 547 | `action:need:h046` |
| 548 | `action:need:h047` |
| 549 | `action:need:h048` |
| 550 | `action:need:h049` |
| 551 | `action:need:h04A` |
| 552 | `action:need:h04B` |
| 553 | `action:need:h04C` |
| 554 | `action:need:h04D` |
| 555 | `action:need:h04E` |
| 556 | `action:need:h04F` |
| 557 | `action:need:h04G` |
| 558 | `action:need:h04H` |
| 559 | `action:need:h04J` |
| 560 | `action:need:h04P` |
| 561 | `action:need:h04Q` |
| 562 | `action:need:h04S` |
| 563 | `action:need:h04U` |
| 564 | `action:need:h055` |
| 565 | `action:need:h057` |
| 566 | `action:need:h058` |
| 567 | `action:need:h059` |
| 568 | `action:need:h05A` |
| 569 | `action:need:h05B` |
| 570 | `action:need:h05C` |
| 571 | `action:need:h05E` |
| 572 | `action:need:h05F` |
| 573 | `action:need:h05I` |
| 574 | `action:need:h05K` |
| 575 | `action:need:h05L` |
| 576 | `action:need:h05S` |
| 577 | `action:need:h05V` |
| 578 | `action:need:h05W` |
| 579 | `action:need:h05X` |
| 580 | `action:need:h05Y` |
| 581 | `action:need:h060` |
| 582 | `action:need:h065` |
| 583 | `action:need:h06A` |
| 584 | `action:need:h06G` |
| 585 | `action:need:h06T` |
| 586 | `action:need:h06U` |
| 587 | `action:need:h06V` |
| 588 | `action:need:h06W` |
| 589 | `action:need:h06X` |
| 590 | `action:need:h06Y` |
| 591 | `action:need:h06Z` |
| 592 | `action:need:h070` |
| 593 | `action:need:h071` |
| 594 | `action:need:h072` |
| 595 | `action:need:h073` |
| 596 | `action:need:h07I` |
| 597 | `action:need:h07L` |
| 598 | `action:need:h07M` |
| 599 | `action:need:h07N` |
| 600 | `action:need:h081` |
| 601 | `action:need:h083` |
| 602 | `action:need:h084` |
| 603 | `action:need:h087` |
| 604 | `action:need:h08I` |
| 605 | `action:need:h08M` |
| 606 | `action:need:h08R` |
| 607 | `action:need:h08S` |
| 608 | `action:need:h09K` |
| 609 | `action:need:h09L` |
| 610 | `action:need:h09M` |
| 611 | `action:need:h09N` |
| 612 | `action:need:h09R` |
| 613 | `action:need:h09V` |
| 614 | `action:need:h09W` |
| 615 | `action:need:h09X` |
| 616 | `action:need:h09Z` |
| 617 | `action:need:h0A2` |
| 618 | `action:need:h0A6` |
| 619 | `action:need:h0AC` |
| 620 | `action:need:h0AH` |
| 621 | `action:need:h0AI` |
| 622 | `action:need:h0AN` |
| 623 | `action:need:h0BC` |
| 624 | `action:need:h0BF` |
| 625 | `action:need:h0C2` |
| 626 | `action:need:h0CC` |
| 627 | `action:need:h0CI` |
| 628 | `action:need:h0CJ` |
| 629 | `action:need:h0CK` |
| 630 | `action:need:h0CM` |
| 631 | `action:have:H05N` |
| 632 | `action:have:H08U` |
| 633 | `action:have:H08V` |
| 634 | `action:have:H08W` |
| 635 | `action:have:H08X` |
| 636 | `action:have:H08Y` |
| 637 | `action:have:H08Z` |
| 638 | `action:have:H090` |
| 639 | `action:have:H091` |
| 640 | `action:have:H092` |
| 641 | `action:have:H094` |
| 642 | `action:have:H095` |
| 643 | `action:have:H096` |
| 644 | `action:have:H097` |
| 645 | `action:have:H098` |
| 646 | `action:have:H099` |
| 647 | `action:have:H09A` |
| 648 | `action:have:H09B` |
| 649 | `action:have:H09E` |
| 650 | `action:have:H09F` |
| 651 | `action:have:H09H` |
| 652 | `action:have:H09I` |
| 653 | `action:have:H0AA` |
| 654 | `action:have:H0B2` |
| 655 | `action:have:H0B4` |
| 656 | `action:have:H0B5` |
| 657 | `action:have:H0BD` |
| 658 | `action:have:H0BL` |
| 659 | `action:have:H0BX` |
| 660 | `action:have:H0CO` |
| 661 | `action:have:h001` |
| 662 | `action:have:h002` |
| 663 | `action:have:h003` |
| 664 | `action:have:h004` |
| 665 | `action:have:h005` |
| 666 | `action:have:h006` |
| 667 | `action:have:h007` |
| 668 | `action:have:h008` |
| 669 | `action:have:h009` |
| 670 | `action:have:h00A` |
| 671 | `action:have:h00B` |
| 672 | `action:have:h00C` |
| 673 | `action:have:h00D` |
| 674 | `action:have:h00E` |
| 675 | `action:have:h00F` |
| 676 | `action:have:h00G` |
| 677 | `action:have:h00H` |
| 678 | `action:have:h00I` |
| 679 | `action:have:h00J` |
| 680 | `action:have:h00K` |
| 681 | `action:have:h00L` |
| 682 | `action:have:h00M` |
| 683 | `action:have:h00N` |
| 684 | `action:have:h00O` |
| 685 | `action:have:h00P` |
| 686 | `action:have:h00Q` |
| 687 | `action:have:h00R` |
| 688 | `action:have:h00S` |
| 689 | `action:have:h00T` |
| 690 | `action:have:h00U` |
| 691 | `action:have:h00V` |
| 692 | `action:have:h00W` |
| 693 | `action:have:h00X` |
| 694 | `action:have:h00Y` |
| 695 | `action:have:h00Z` |
| 696 | `action:have:h010` |
| 697 | `action:have:h011` |
| 698 | `action:have:h012` |
| 699 | `action:have:h013` |
| 700 | `action:have:h014` |
| 701 | `action:have:h015` |
| 702 | `action:have:h016` |
| 703 | `action:have:h017` |
| 704 | `action:have:h018` |
| 705 | `action:have:h019` |
| 706 | `action:have:h01A` |
| 707 | `action:have:h01B` |
| 708 | `action:have:h01C` |
| 709 | `action:have:h01D` |
| 710 | `action:have:h01E` |
| 711 | `action:have:h01F` |
| 712 | `action:have:h01G` |
| 713 | `action:have:h01H` |
| 714 | `action:have:h01I` |
| 715 | `action:have:h01J` |
| 716 | `action:have:h01K` |
| 717 | `action:have:h01L` |
| 718 | `action:have:h01M` |
| 719 | `action:have:h01N` |
| 720 | `action:have:h01O` |
| 721 | `action:have:h01P` |
| 722 | `action:have:h01Q` |
| 723 | `action:have:h01R` |
| 724 | `action:have:h01S` |
| 725 | `action:have:h01T` |
| 726 | `action:have:h01U` |
| 727 | `action:have:h01V` |
| 728 | `action:have:h01W` |
| 729 | `action:have:h01X` |
| 730 | `action:have:h01Y` |
| 731 | `action:have:h01Z` |
| 732 | `action:have:h020` |
| 733 | `action:have:h021` |
| 734 | `action:have:h022` |
| 735 | `action:have:h023` |
| 736 | `action:have:h024` |
| 737 | `action:have:h025` |
| 738 | `action:have:h026` |
| 739 | `action:have:h027` |
| 740 | `action:have:h028` |
| 741 | `action:have:h029` |
| 742 | `action:have:h02A` |
| 743 | `action:have:h02B` |
| 744 | `action:have:h02C` |
| 745 | `action:have:h02D` |
| 746 | `action:have:h02E` |
| 747 | `action:have:h02F` |
| 748 | `action:have:h02G` |
| 749 | `action:have:h02H` |
| 750 | `action:have:h02I` |
| 751 | `action:have:h02J` |
| 752 | `action:have:h02K` |
| 753 | `action:have:h02L` |
| 754 | `action:have:h02M` |
| 755 | `action:have:h02N` |
| 756 | `action:have:h02O` |
| 757 | `action:have:h02P` |
| 758 | `action:have:h02Q` |
| 759 | `action:have:h02R` |
| 760 | `action:have:h02S` |
| 761 | `action:have:h02T` |
| 762 | `action:have:h02U` |
| 763 | `action:have:h02V` |
| 764 | `action:have:h02W` |
| 765 | `action:have:h02X` |
| 766 | `action:have:h02Y` |
| 767 | `action:have:h02Z` |
| 768 | `action:have:h030` |
| 769 | `action:have:h031` |
| 770 | `action:have:h032` |
| 771 | `action:have:h033` |
| 772 | `action:have:h034` |
| 773 | `action:have:h035` |
| 774 | `action:have:h036` |
| 775 | `action:have:h037` |
| 776 | `action:have:h038` |
| 777 | `action:have:h039` |
| 778 | `action:have:h03A` |
| 779 | `action:have:h03B` |
| 780 | `action:have:h03C` |
| 781 | `action:have:h03E` |
| 782 | `action:have:h03F` |
| 783 | `action:have:h03G` |
| 784 | `action:have:h03H` |
| 785 | `action:have:h03I` |
| 786 | `action:have:h03J` |
| 787 | `action:have:h03K` |
| 788 | `action:have:h03L` |
| 789 | `action:have:h03M` |
| 790 | `action:have:h03N` |
| 791 | `action:have:h03O` |
| 792 | `action:have:h03P` |
| 793 | `action:have:h03Q` |
| 794 | `action:have:h03R` |
| 795 | `action:have:h03S` |
| 796 | `action:have:h03T` |
| 797 | `action:have:h03U` |
| 798 | `action:have:h03V` |
| 799 | `action:have:h03W` |
| 800 | `action:have:h03X` |
| 801 | `action:have:h03Y` |
| 802 | `action:have:h03Z` |
| 803 | `action:have:h040` |
| 804 | `action:have:h041` |
| 805 | `action:have:h042` |
| 806 | `action:have:h043` |
| 807 | `action:have:h044` |
| 808 | `action:have:h045` |
| 809 | `action:have:h046` |
| 810 | `action:have:h047` |
| 811 | `action:have:h048` |
| 812 | `action:have:h049` |
| 813 | `action:have:h04A` |
| 814 | `action:have:h04B` |
| 815 | `action:have:h04C` |
| 816 | `action:have:h04D` |
| 817 | `action:have:h04E` |
| 818 | `action:have:h04F` |
| 819 | `action:have:h04G` |
| 820 | `action:have:h04H` |
| 821 | `action:have:h04J` |
| 822 | `action:have:h04P` |
| 823 | `action:have:h04Q` |
| 824 | `action:have:h04S` |
| 825 | `action:have:h04U` |
| 826 | `action:have:h055` |
| 827 | `action:have:h057` |
| 828 | `action:have:h058` |
| 829 | `action:have:h059` |
| 830 | `action:have:h05A` |
| 831 | `action:have:h05B` |
| 832 | `action:have:h05C` |
| 833 | `action:have:h05E` |
| 834 | `action:have:h05F` |
| 835 | `action:have:h05I` |
| 836 | `action:have:h05K` |
| 837 | `action:have:h05L` |
| 838 | `action:have:h05S` |
| 839 | `action:have:h05V` |
| 840 | `action:have:h05W` |
| 841 | `action:have:h05X` |
| 842 | `action:have:h05Y` |
| 843 | `action:have:h060` |
| 844 | `action:have:h065` |
| 845 | `action:have:h06A` |
| 846 | `action:have:h06G` |
| 847 | `action:have:h06T` |
| 848 | `action:have:h06U` |
| 849 | `action:have:h06V` |
| 850 | `action:have:h06W` |
| 851 | `action:have:h06X` |
| 852 | `action:have:h06Y` |
| 853 | `action:have:h06Z` |
| 854 | `action:have:h070` |
| 855 | `action:have:h071` |
| 856 | `action:have:h072` |
| 857 | `action:have:h073` |
| 858 | `action:have:h07I` |
| 859 | `action:have:h07L` |
| 860 | `action:have:h07M` |
| 861 | `action:have:h07N` |
| 862 | `action:have:h081` |
| 863 | `action:have:h083` |
| 864 | `action:have:h084` |
| 865 | `action:have:h087` |
| 866 | `action:have:h08I` |
| 867 | `action:have:h08M` |
| 868 | `action:have:h08R` |
| 869 | `action:have:h08S` |
| 870 | `action:have:h09K` |
| 871 | `action:have:h09L` |
| 872 | `action:have:h09M` |
| 873 | `action:have:h09N` |
| 874 | `action:have:h09R` |
| 875 | `action:have:h09V` |
| 876 | `action:have:h09W` |
| 877 | `action:have:h09X` |
| 878 | `action:have:h09Z` |
| 879 | `action:have:h0A2` |
| 880 | `action:have:h0A6` |
| 881 | `action:have:h0AC` |
| 882 | `action:have:h0AH` |
| 883 | `action:have:h0AI` |
| 884 | `action:have:h0AN` |
| 885 | `action:have:h0BC` |
| 886 | `action:have:h0BF` |
| 887 | `action:have:h0C2` |
| 888 | `action:have:h0CC` |
| 889 | `action:have:h0CI` |
| 890 | `action:have:h0CJ` |
| 891 | `action:have:h0CK` |
| 892 | `action:have:h0CM` |
| 893 | `state:best_ready_power_log` |
| 894 | `state:best_ready_gap` |
| 895 | `state:power_need_ratio` |
| 896 | `state:round_deadline_pressure` |
| 897 | `action:kind:buy_h0ax` |
| 898 | `action:kind:buy_h0al` |
| 899 | `obs:in_combat` |
| 900 | `obs:combat_time_frac` |
| 901 | `action:kind:trait` |
| 902 | `deprecated:trait:proc_ev_gain` |
| 903 | `deprecated:trait:radius_gain` |
| 904 | `obs:trait_points` |
| 905 | `trait:spell:A0RN` |
| 906 | `trait:spell:A0SF` |
| 907 | `trait:spell:A12I` |
| 908 | `trait:target_same_raw_count` |
| 909 | `trait:target_proc_ability_level` |
| 910 | `action:kind:navi:UPo:3` |
| 911 | `action:kind:trait_engineering` |
| 912 | `action:kind:open_wisp` |
| 913 | `action:kind:open_evolution` |
| 914 | `obs:held_wisps` |
| 915 | `obs:navi_trait_engineering` |
| 916 | `action:kind:select_wisp_pick` |
| 917 | `select_wisp:raw:h003` |
| 918 | `select_wisp:raw:h002` |
| 919 | `select_wisp:raw:h001` |
| 920 | `select_wisp:raw:h007` |
| 921 | `select_wisp:raw:h004` |
| 922 | `select_wisp:raw:h008` |
| 923 | `select_wisp:raw:h005` |
| 924 | `select_wisp:raw:h009` |
| 925 | `select_wisp:raw:h006` |
| 926 | `action:kind:navi:UPo:2` |
| 927 | `action:kind:wildcard` |
| 928 | `obs:wildcard_charges` |
| 929 | `wildcard:target_same_raw_count` |
| 930 | `action:kind:navi:PPo:1` |
| 931 | `action:kind:navi:PPo:2` |
| 932 | `navi_ppo:rare_reroll_charges` |
| 933 | `gamble_h06D:pv_casino` |
| 934 | `gamble_h06D:pv_risk_hedge` |
| 935 | `action:kind:reroll` |
| 936 | `reroll:caster_in_oO` |
| 937 | `reroll:charges` |
| 938 | `reroll:free_lumber` |
| 939 | `reroll:caster_same_raw_count` |
| 940 | `action:kind:move:entry` |
| 941 | `action:kind:move:exit` |
| 942 | `action:kind:move:oc` |
| 943 | `action:kind:move:start` |
| 944 | `action:kind:stop` |
| 945 | `spatial:unit_speed` |
| 946 | `spatial:unit_in_story` |
| 947 | `spatial:unit_order_move` |
| 948 | `action:kind:navi:UPo:1` |
| 949 | `obs:fusion_counter_total` |
| 950 | `obs:navi_iseogi` |
| 951 | `action:kind:navi:PPo:3` |
| 952 | `action:kind:exchange:A0CI` |
| 953 | `action:kind:exchange:A0EZ` |
| 954 | `action:kind:exchange:A0DB` |
| 955 | `action:kind:exchange:A0IY` |
| 956 | `action:kind:exchange:A0JR` |
| 957 | `obs:kompu` |
| 958 | `obs:navi_exchange` |
| 959 | `action:kind:navi:gPo:1` |
| 960 | `action:kind:navi:gPo:2` |
| 961 | `action:kind:navi:gPo:3` |
| 962 | `obs:top_tier_count` |
| 963 | `obs:vv_paewang` |
| 964 | `action:kind:navi:CPo:1` |
| 965 | `action:kind:navi:CPo:2` |
| 966 | `action:kind:navi:CPo:3` |
| 967 | `obs:unique_dig_stack` |
| 968 | `obs:navi_best_help` |
| 969 | `action:kind:recycle` |
| 970 | `obs:recycle_count_mod3` |
| 971 | `recycle:target_same_raw_count` |
| 972 | `action:kind:quest_swap` |
| 973 | `obs:quest_swap_used` |
| 974 | `obs:quest_done_count` |
| 975 | `quest_swap:rounds_left_frac` |
| 976 | `quest_swap:slot_index` |
| 977 | `quest_swap:slot_code_index` |
| 978 | `action:out_dmg_min_log` |
| 979 | `action:out_dmg_max_log` |
| 980 | `state:army_dmg_min_log` |
| 981 | `state:army_dmg_max_log` |
| 982 | `state:unit_cap` |
| 983 | `state:fuses_this_round` |
| 984 | `action:kind:open_e017` |
| 985 | `action:kind:open_e019` |
| 986 | `action:kind:open_e016` |
| 987 | `obs:held_e017` |
| 988 | `obs:held_e019` |
| 989 | `obs:held_e016` |
| 990 | `obs:story_stage` |
| 991 | `obs:story_hp_frac` |
| 992 | `action:kind:wait` |
| 993 | `obs:pending_casts` |
| 994 | `obs:on_cooldown` |
| 995 | `action:target_casting` |
| 996 | `action:kind:open_e01A:mc` |
| 997 | `action:kind:open_e01A:Gc` |
| 998 | `action:kind:open_e01A:rc` |
| 999 | `obs:held_e01A` |
| 1000 | `obs:item_flag:AI00` |
| 1001 | `obs:item_flag:AI01` |
| 1002 | `obs:item_flag:AI02` |
| 1003 | `obs:nv` |
| 1004 | `action:kind:trait:A186` |
| 1005 | `action:kind:trait:A0DE` |
| 1006 | `action:kind:navi:random` |
| 1007 | `action:kind:exchange:A0BV` |
| 1008 | `action:kind:exchange:A0MA` |
| 1009 | `action:kind:warehouse:store` |
| 1010 | `action:kind:warehouse:take` |
| 1011 | `action:kind:warehouse:ao_toggle` |
| 1012 | `obs:ao` |
| 1013 | `action:kind:berry_shop:skin` |
| 1014 | `obs:berries` |
| 1015 | `action:kind:hidden` |
| 1016 | `interaction:held_wisps:open_wisp` |
| 1017 | `interaction:select_wisps:select_wisp*` |
| 1018 | `interaction:gold:buy_supply` |
| 1019 | `interaction:gold:buy_wood` |
| 1020 | `interaction:gold:buy_h0az` |
| 1021 | `interaction:gold:buy_h06f` |
| 1022 | `interaction:wood:buy_supply` |
| 1023 | `interaction:line_count:advance` |
| 1024 | `interaction:army_size:fuse*` |
| 1025 | `interaction:boss:fuse*` |
| 1026 | `interaction:boss:advance` |
| 1027 | `interaction:high_made:fuse*` |
| 1028 | `interaction:fusions_total:fuse*` |
| 1029 | `interaction:select_wisps:quest_swap*` |
| 1030 | `interaction:wood:quest_swap*` |
| 1031 | `interaction:kompu:exchange:A0DB` |
| 1032 | `interaction:high_stock:buy_h0az` |
| 1033 | `interaction:story_stage:story_attack` |
| 1034 | `interaction:trait_points:ascend` |
| 1035 | `fuse_output:strength` |
| 1036 | `fuse_output:strong` |
| 1037 | `fuse_output:strength_log` |
| 1038 | `fuse_output:affordable` |
| 1039 | `fuse_output:net_sign` |
| 1040 | `fuse_output:potential` |
| 1041 | `select_wisp:held_frac` |
| 1042 | `fuse_output:gold_affordable` |
| 1043 | `research:army_affected_count` |
| 1044 | `research:army_dmg_gain_log` |
| 1045 | `select_wisp:completes_recipe` |
| 1046 | `select_wisp:high_recipe_gain` |
| 1047 | `fuse:feeds_high_recipe` |
| 1048 | `fuse:breaks_near_high_recipe` |
| 1049 | `action:kind:open_chest` |
| 1050 | `action:kind:mission` |
| 1051 | `action:kind:kc_cast` |
| 1052 | `action:kind:alchemy` |
| 1053 | `action:kind:open_e015` |
| 1054 | `action:kind:fortune` |
| 1055 | `action:kind:isekai_reroll` |
| 1056 | `action:kind:buy_h0aw` |
| 1057 | `action:kind:unique_dig` |
| 1058 | `action:kind:open_bundle` |
| 1059 | `action:kind:parse_glyph` |
| 1060 | `action:kind:trait_any` |
| 1061 | `fuse:boss_pct_proc` |
| 1062 | `fuse:armor_shred` |
| 1063 | `alchemy:unit_dps_norm` |
| 1064 | `alchemy:unit_in_high_recipe` |
| 1065 | `state:line_armor_max` |
| 1066 | `state:army_armor_shred` |
| 1067 | `state:has_boss_pct_unit` |
| 1068 | `state:story_r35_deficit` |
| 1069 | `state:r35_rounds_left` |
| 1070 | `state:egghead_urgency` |
| 1071 | `state:h0aw_tickets` |
| 1072 | `state:held_e015` |
| 1073 | `tree:select_wisp_demand` |
| 1074 | `tree:fuse_advances_closest_high` |
| 1075 | `tree:fuse_steals_from_closest_high` |
| 1076 | `tree:fuse_completes_or_steps_high` |
| 1077 | `state:closest_legend_completion` |
| 1078 | `state:closest_mythic_completion` |
| 1079 | `fuse:new_armor_shred` |
| 1080 | `fuse:stun_power` |
| 1081 | `fuse:slow_power` |
| 1082 | `fuse:aoe_line_clear` |
| 1083 | `fuse:is_magic_or_univ` |
| 1084 | `state:army_stun_power` |
| 1085 | `state:army_slow_power` |
| 1086 | `state:army_aoe_dps_frac` |
| 1087 | `state:army_physical_dps_frac` |


## Leak Audit — Pure Map-Native Unit-Card Synergy Specs (2026-11-20, 1079 -> 1088)

- Strictly appended 9 pure, map-visible unit-card combat-spec features (`1079..=1087`) after `state:closest_mythic_completion` (`1078`), preserving `0..1079` as an exact prefix so `LinearSoftmaxPolicy::from_json` and `or_ordr_mlp::Checkpoint::upgrade_prefix` zero-pad v5 checkpoints seamlessly with bit-identical logits and values.
- **Data sources (100% map-visible, leak-free):** precomputed ONCE at `tables()` load time from static `MapData::global()` object tables (`war3map.w3u` / `war3map.w3a` / `skills`) and combined with the player's currently visible army multiset (`observation.army`):
  1. `armor_shred_bits`: deduplicated `(shred_bit_id, positive_shred)` per unit from `AHad` enemy armor-reduction auras (`MapData::auras`), indexed into a 256-bit `ShredMask` for O(1) per-action duplicate checking.
  2. `stun_power(raw)` in `[0.0, 1.0]`: from `AHbh` bash (`MapData::bashes`, `1.0` when `(Hbh1/100)*adur >= 0.30`, `0.5` for minor bash `adur > 0.05`), `A0VF`/`A11Y`, stun/sleep/purge casts (`MapData::casts`), and `MapData::army_actives` stun rows.
  3. `slow_power(raw)` in `[0.0, 1.0]`: from `AOae` enemy movement-speed slow auras (`MapData::aura_extents` / `dummy_auras`, `A0KS`, normalized `(-Oae1 / 0.50).clamp(0.0, 1.0)`) and slow/silence/banish/purge casts (`MapData::casts`).
  4. `aoe_line_clear(raw)` in `[0.0, 1.0]`: from weapon splash (`ua1f`/`ua1h`/`ua1q`, `1.0` if `>= 200`, `0.5` if `> 0`), AoE proc skills (`MapData::skills`, `1.0` if `radius >= 300`, `0.5` if `> 0`), multi-shot (`MapData::multis`, `1.0` if `>= 3` extra targets, `0.5` if `>= 1`), and Orb/Phoenix AoE (`MapData::army_orb_fires`, `MapData::army_phoenix`).
  5. `is_magic_or_univ(raw)`: `true` if `ua1t` is `"magic"` or `"chaos"`, OR `MapData::skills` carries a `UNIVERSAL`/`MAGIC` damage type or `boss_pct > 0`; `false` for pure physical units.
- **Action slots (`1079..=1083`, `act!`, `0.0` in state pass & non-`fuse:` actions):**
  - `fuse:new_armor_shred` (`1079`): sum of `shred_amount` over `fuse` output's `AHad` auras whose ability ID is NOT already in `owned_shred_abilities`, normalized `(added / 60.0).clamp(0.0, 1.0)`.
  - `fuse:stun_power` (`1080`): `stun_power(fuse_output)` in `[0.0, 1.0]`.
  - `fuse:slow_power` (`1081`): `slow_power(fuse_output)` in `[0.0, 1.0]`.
  - `fuse:aoe_line_clear` (`1082`): `aoe_line_clear(fuse_output)` in `[0.0, 1.0]`.
  - `fuse:is_magic_or_univ` (`1083`): `1.0` if `is_magic_or_univ(fuse_output)` else `0.0`.
- **State slots (`1084..=1087`, `state!`, computed once per decision in `compute_state_features`, identical across all actions):**
  - `state:army_stun_power` (`1084`): `clamp_top(sum_over_army(stun_power(raw)) / 4.0, 1.5)`.
  - `state:army_slow_power` (`1085`): `clamp_top(sum_over_distinct_slow_units(slow_power(raw)) / 3.0, 1.5)`.
  - `state:army_aoe_dps_frac` (`1086`): `(sum base dps of AoE units in army / total army base dps.max(1.0)).clamp(0.0, 1.0)`.
  - `state:army_physical_dps_frac` (`1087`): `(sum base dps of physical (!is_magic_or_univ) units in army / total army base dps.max(1.0)).clamp(0.0, 1.0)`.
- **No hidden-state leak:** none of the 9 features reads RNG state, future spawns, hidden enemy internals, or `boss_timeout`, verified by `v6_unit_card_synergy_specs_work`.
- Updated `FEATURE_WIDTH` (`1016 + INTERACTION_TERMS.len() + 53 = 1088`), `PINNED_FEATURE_COUNT = 1088`, and `PINNED_FEATURE_FINGERPRINT = 0b111cf0a056060a4d716e4bcdf10b23c2c3fcfa63246f75394b93183a25674b`.


## Leak Audit — Recursive Combination-Tree ("조합도우미") Tail Features (2026-11-20, 1073 -> 1079)

- Strictly appended 6 map-visible, deterministic tail features (`1073..=1078`) after `state:held_e015` (`1072`), preserving `0..1073` as an exact prefix so `LinearSoftmaxPolicy::from_json` and `or_ordr_mlp::Checkpoint::upgrade_prefix` zero-pad v4 checkpoints seamlessly with bit-identical logits and values.
- **Data sources (100% map-visible, leak-free):** computed strictly from:
  1. the player's currently visible army multiset (`observation.army`), and
  2. the static in-game recipe DAG (`tables.recipes`, `tables.unit_stats`/`extra_unit_base_dps`, `tables.boss_pct_units`, and `tables.armor_shred_auras`).
- **Precomputed recursive matcher (`ComboTree` -> `TreeState`, computed once per decision in `compute_state_features`):**
  - High-tier targets (`HighTarget`): every recipe whose primary output has `dps >= 25_000` (Legend / Hidden / Mythic / Transcend / Immortal / Eternal), `is_boss_pct_unit` (`h0CK`), or `armor_shred >= 40`. Tier weights: `1.0` (`dps >= 100k` or boss %HP proc), `0.75` (`dps >= 25k`), `0.6` (armor shredder `>= 40`).
  - Top-down greedy matching against `observation.army` (with cycle guard and max depth 6) computes leaf-equivalent `completion(T) = covered_base_units / total_base_units` in `[0, 1]`, recursive `missing_demand[u] = max(completion(T) * tier_weight)` across all missing sub-ingredients (plus `T.out` when `completion(T) == 1.0`), and `protected_priority[u]` / `protected_needed[u]` for already-owned pieces contributing to any target with `completion(T) >= 0.45`.
- **Action slots (`1073..=1076`, `act!`, `0.0` in state pass):**
  - `tree:select_wisp_demand` (`1073`): `missing_demand[raw]` for `select_wisp:<raw>`, `0.0` for all other actions.
  - `tree:fuse_advances_closest_high` (`1074`): for `fuse:<ab>` outputting `out_raw`, `max(tier_weight(out_raw), missing_demand[out_raw])` if `out_raw` is itself a high-tier target, else `missing_demand[out_raw]`; `0.0` for non-fuse actions.
  - `tree:fuse_steals_from_closest_high` (`1075`): for `fuse:<ab>`, max `protected_priority[in_raw]` over any input whose remaining count drops below `protected_needed[in_raw]` with `protected_priority[in_raw] > fuse_advances_closest_high`, else `0.0`.
  - `tree:fuse_completes_or_steps_high` (`1076`): for `fuse:<ab>`, `1.0` if `<ab>` directly outputs a high-tier target, `0.5 * missing_demand[out_raw]` if `<ab>` directly produces a missing 1-step ingredient of a high-tier target with `completion >= 0.5`, else `0.0`.
- **State slots (`1077..=1078`, `state!`, identical across all actions):**
  - `state:closest_legend_completion` (`1077`): max `completion(T)` across all high-tier targets with `dps >= 25_000` or `is_boss_pct_unit`.
  - `state:closest_mythic_completion` (`1078`): max `completion(T)` across all high-tier targets with `dps >= 100_000`.
- **No hidden-state leak:** none of the 6 features reads RNG state, future spawns, hidden enemy internals, or `boss_timeout`, verified by `v5_recursive_combo_tree_features_work_across_multihop_chains`.
- Updated `FEATURE_WIDTH` (`1016 + INTERACTION_TERMS.len() + 44 = 1079`), `PINNED_FEATURE_COUNT = 1079`, and `PINNED_FEATURE_FINGERPRINT = ea508bac6aa67552aba7df0b413d33a2d5aa20e5a972453b5ca6b0e34b0afb49`.


## Leak Audit — Zero-Blindspot v4 Tail Features (2026-11-20, 1049 -> 1073)

- Strictly appended 24 map-visible tail features (`1049..=1072`) after `fuse:breaks_near_high_recipe` (`1048`), preserving every prior schema (`1043`, `1045`, `1049`) as a strict prefix so `LinearSoftmaxPolicy::from_json` and `or_ordr_mlp::Checkpoint::upgrade_prefix` zero-pad seamlessly with bit-identical logits and values.
- **Action-kind discriminators (`1049..=1060`, `act!`)**: `open_chest`, `mission:*`, `kc_cast:*`, `alchemy:*`, `open_e015`, `fortune`, `isekai_reroll:*`, `buy_h0aw`, `unique_dig`, `open_bundle:*`, `parse_glyph`, and `trait:*` (previously all-zero action rows, eliminating action-identity collapse between destructive `alchemy:<uid>` and free reward actions).
- **Combat-role & destructive-action features (`1061..=1064`, `act!`)**:
  - `fuse:boss_pct_proc` (`1061`): `1.0` if `fuse:<ab>` outputs a map %HP boss-proc carrier (`h0CK` `A0K6`, 2.5% boss current HP UNIVERSAL proc from `war3map` skill table).
  - `fuse:armor_shred` (`1062`): distinct-aura `AHad` enemy armor reduction of `fuse:<ab>` output normalized by `60.0` (`clamp(0.0, 1.0)`), derived from static `war3map.w3a`/`war3map.w3u` `AHad` tables.
  - `alchemy:unit_dps_norm` (`1063`) & `alchemy:unit_in_high_recipe` (`1064`): for `alchemy:<uid>` and `sell:<tier>:<uid>`, target unit's static card base damage (`ua1b / 625_000`) and whether destroying one copy reduces the completion ratio of any `>= 0.5`-complete high-tier recipe (`output_potential >= 25_000`).
- **Map-visible state scalars (`1065..=1072`, `state!`)**:
  - `state:line_armor_max` (`1065`): `clamp_top(observation.line_armor_max / 400.0, 1.5)` (visible unit armor on the lane).
  - `state:army_armor_shred` (`1066`): total distinct-aura `AHad` armor reduction owned by `observation.army` (`clamp_top(total / 200.0, 1.5)`).
  - `state:has_boss_pct_unit` (`1067`): `1.0` if `observation.army` owns a %HP boss-proc carrier (`h0CK`).
  - `state:story_r35_deficit` (`1068`) & `state:r35_rounds_left` (`1069`): round-35 story deadline deficit (`req = 10/12/13/14` for Hard/Hell/God/Nightmare) and remaining rounds fraction `((35 - round) / 35)` while `round <= 35`, `0.0` otherwise.
  - `state:egghead_urgency` (`1070`): Egghead (`n009`) urgency from visible HUD timers (`0.0` idle, `0.5` while 120 s spawn timer `story_egghead_at` is armed, `0.5 + 0.5 * (1 - remaining / 240)` over the 240 s kill deadline `story_egghead_deadline`).
  - `state:h0aw_tickets` (`1071`) & `state:held_e015` (`1072`): visible 이세계 ticket stock (`h0aw_tickets / 5.0`, clamped at `2.0`) and held `e015` wisps (`held_e015 / 3.0`, clamped at `2.0`).
- **Companion fixes**:
  - Expanded `tables.research_targets` with the full `war3map` MSF upgrade cascade (`R000` -> 8 children = 87 units, `R002` -> 2 = 26 units, `R003` -> 5 = 68 units, `R004` -> 5 = 33 units) so `research:army_affected_count`, `research:army_dmg_gain_log`, and `research_benefits_army` cover cascaded units.
  - Fixed `action_cost("isekai_gamble")` to return `(3500.0, 5.0)` matching `buy_h0aw` / `mask.rs`.
  - Opened `action_supported` for all map `trait:*` tokens (`trait:<4cc>@<uid>` and `trait:<uid>:<4cc>`) instead of dropping 57 of 60 `Kdt(12)` traits.
- **No hidden-state leak:** none of the 24 features reads RNG state, future spawns, hidden enemy internals, or round-boundary diagnostics (`boss_timeout`), verified by `combat_role_alchemy_and_difficulty_state_tail_features_work`.
- Updated `FEATURE_WIDTH` (`1016 + INTERACTION_TERMS.len() + 38 = 1073`), `PINNED_FEATURE_COUNT = 1073`, and `PINNED_FEATURE_FINGERPRINT = 4f459a1fbd72f732cb87043e4e2913e505d286b03c0e6333d08ca4c414ee9aa9`.


## Leak Audit — Combination-Tree Action Features (2026-11-20, 1045 -> 1049)

- Added four strictly appended tail action features (`1045`: `select_wisp:completes_recipe`, `1046`: `select_wisp:high_recipe_gain`, `1047`: `fuse:feeds_high_recipe`, `1048`: `fuse:breaks_near_high_recipe`) after `research:army_dmg_gain_log`, preserving every prior schema (including the 1043-wide and 1045-wide schemas) as a strict prefix.
- **No hidden-state leak:** all four features are computed strictly from:
  1. the player's currently visible army (`observation.army`), and
  2. the static in-game combination table (`war3map` `recipes` and `unit_stats` embedded in `data/learner_v28.json`, the same static tables already used for `fuse_output:strength` and `fuse_output:potential`).
- None of the four features reads RNG state, future spawns, enemy internals, or round-boundary diagnostics (`boss_timeout`):
  - `select_wisp:completes_recipe` and `select_wisp:high_recipe_gain` evaluate to `0.0` for all non-`select_wisp:*` actions.
  - `fuse:feeds_high_recipe` and `fuse:breaks_near_high_recipe` evaluate to `0.0` for all non-`fuse:*` actions.
- Updated `FEATURE_WIDTH` (`1016 + INTERACTION_TERMS.len() + 14 = 1049`), `PINNED_FEATURE_COUNT = 1049`, and `PINNED_FEATURE_FINGERPRINT = 9a18846c1b1d81ed7680bc459984904edadc29a3bcf0d8738123ff9b965a7729`. Older 1043-wide and 1045-wide linear and MLP checkpoints load via strict-prefix zero-padding with bit-identical logits and values.


## Leak Audit — Research Army Features (2026-11-20, 1043 -> 1045)

- Added two strictly appended tail action features (`1043`: `research:army_affected_count`, `1044`: `research:army_dmg_gain_log`) after `fuse_output:gold_affordable`, preserving every prior schema (including the 1043-wide schema) as a strict prefix.
- **No hidden-state leak:** both features are computed strictly from:
  1. the player's currently visible army (`observation.army`),
  2. the player's currently visible upgrade levels (`observation.upgrades`), and
  3. the static map unit-card bonus table extracted from `war3map.w3q` (`upgrade_bonus` in `data/learner_v28.json`, the same static table already used for `shown_damage`).
- Neither feature reads RNG state, future spawns, enemy internals, or round-boundary diagnostics (`boss_timeout`), and both evaluate to `0.0` for all non-`research:*` actions.
- Updated `FEATURE_WIDTH` (`1016 + INTERACTION_TERMS.len() + 10 = 1045`), `PINNED_FEATURE_COUNT = 1045`, and `PINNED_FEATURE_FINGERPRINT = 24d2d05d8ec2a08c6d4198c4c7cc7938dbaa66bc3dc5b6ba6c393b16536f647e`. Older 1043-wide MLP checkpoints load via strict-prefix zero-padding on `q1.weight` and `v1.weight` with bit-identical logits and values.


## Checkpoint 19 (2026-11-15, 누설 검사)
- 특성 누설 검사 2개를 `or-ordr-learn` `linear::tests`에 추가했다. `no_feature_reads_the_round_boundary_diagnostic`는 라운드 경계 진단 플래그 `boss_timeout`을 뒤집어도 `advance`/`story_attack`/`fuse:A00D`/`select_wisp:h006`의 벡터가 같음을 요구한다. `the_feature_vector_is_a_pure_function_of_the_observation`는 같은 관측이 항상 같은 벡터를 내고 호출 순서나 전역 상태에 의존하지 않음을 요구한다.
- `story_stage`와 `combat_length`는 누설이 아니다. 둘 다 플레이어가 화면에서 보는 현재 상태이고(`story_attack`은 `story_stage`를 진행시키는 행동), 첫 작성에서 이 둘을 미래 필드로 묶었다가 테스트가 즉시 잡아내 제외했다.
- 특성 폭은 1043 그대로다(1016 + INTERACTION_TERMS 19 + tail 8). 이번 변경은 특성 목록을 건드리지 않았으므로 재학습 의무는 발생하지 않는다.
- Tests: 757 passed / 0 failed / 68 ignored.
