-- CustomBoardsExample: your own skateboard.
-- Everything in the board is optional: leave a line out and that part stays your own from the game.
-- Turn the mod off and your own board is back. All options: docs/hails-additions/58-custom-boards.md

local chosen = {}

-- The whole deck as one picture. nil = the picture inside deck.glb.
local BACKGROUNDS = {
  ["Nebula"] = nil,
  ["Deep space"] = "deck_deep_space.png",
  ["Stardust"] = "deck_stardust.png",
}

-- Pictures for the bottom of the board only, nose to the left. They take the place of the sky and the moving logo.
local GRAPHICS = {
  ["Leopard"] = "graphic_leopard.png",
  ["Camo"] = "graphic_camo.png",
  ["Fire"] = "graphic_fire.png",
  ["Graffiti"] = "graphic_graffiti.png",
  ["Monster mouth"] = "graphic_monster_mouth.png",
  ["Terminal"] = "graphic_terminal.png",
  ["X-ray"] = "graphic_xray.png",
  ["Whale and squid"] = "graphic_whale_squid.png",
}

-- Griptape: one sheet of grit in any color, cut with a knife. White in a cut picture is cut away, and the gap shows there.
local TAPE = {
  ["Black"] = { 0.24, 0.24, 0.25 },
  ["Gray"] = { 0.5, 0.5, 0.52 },
  ["White"] = { 0.9, 0.9, 0.88 },
  ["Red"] = { 0.68, 0.1, 0.1 },
  ["Orange"] = { 0.9, 0.4, 0.1 },
  ["Yellow"] = { 0.9, 0.75, 0.15 },
  ["Green"] = { 0.07, 0.24, 0.12 },
  ["Teal"] = { 0.15, 0.55, 0.53 },
  ["Blue"] = { 0.14, 0.28, 0.7 },
  ["Purple"] = { 0.42, 0.2, 0.62 },
  ["Pink"] = { 0.92, 0.4, 0.62 },
}
local CUTS = {
  ["None"] = nil,
  ["Lightning"] = "grip/cut_lightning.png",
  ["Bricks"] = "grip/cut_bricks.png",
  ["Shards"] = "grip/cut_shards.png",
  ["Spiderweb"] = "grip/cut_spiderweb.png",
  ["Cross"] = "grip/cut_cross.png",
  ["Leaf"] = "grip/cut_leaf.png",
  ["Slash"] = "grip/cut_slash.png",
  ["Pinstripe"] = "grip/cut_pinstripe.png",
  ["Cracked glass"] = "grip/cut_cracked_glass.png",
  ["Corner web"] = "grip/cut_corner_web.png",
  ["Chain link"] = "grip/cut_chain_link.png",
  ["Map lines"] = "grip/cut_map_lines.png",
  ["Chevrons"] = "grip/cut_chevrons.png",
  ["Checkers"] = "grip/cut_checkers.png",
  ["Barbed wire"] = "grip/cut_barbed_wire.png",
  ["Torn strips"] = "grip/cut_torn_strips.png",
  ["Crossed slashes"] = "grip/cut_crossed_slashes.png",
  ["Circuit"] = "grip/cut_circuit.png",
  ["Dagger"] = "grip/cut_dagger.png",
}

local function griptape()
  local grip = { picture = "grip/tape.png", tint = TAPE[chosen.tape], cut = CUTS[chosen.cut] }
  if grip.cut and chosen.gap == "Wood" then
    grip.gap_picture = "grip/maple.png"
  elseif grip.cut then
    grip.gap = TAPE[chosen.gap]
  end
  return grip
end

-- The same wheels with different bearings in them, and the same trucks with other bolts.
local BEARINGS = {
  ["Standard"] = "wheels.glb",
  ["Red"] = "wheels_red.glb",
  ["Black"] = "wheels_black.glb",
  ["Bronze"] = "wheels_bronze.glb",
  ["Purple"] = "wheels_purple.glb",
  ["Charcoal"] = "wheels_charcoal.glb",
  ["Red on black"] = "wheels_red_black.glb",
  ["Blackout"] = "wheels_blackout.glb",
  ["Slime"] = "wheels_slime.glb",  -- glows: its material has a light of its own
}
local BOLTS = {
  ["Standard"] = "trucks.glb",
  ["Gold star screws"] = "trucks_gold_bolts.glb",
}

local function show()
  -- What moves underneath: one picture holding all its frames, left to right, top to bottom.
  -- See-through parts show the deck. A picture that stands still needs only "picture".
  local underneath = { picture = "logo_sheet.png", columns = 5, rows = 22, frames = 110, fps = 8 }
  if GRAPHICS[chosen.background] then
    underneath = { picture = GRAPHICS[chosen.background] }
  end
  sdk.board.set({
    deck = {
      model = "deck.glb",
      picture = BACKGROUNDS[chosen.background],
      graphic = underneath,
      grip = griptape(),
      -- edge = { picture = "my_edge.png" },  -- the sides
    },
    trucks = { model = BOLTS[chosen.bolts] },
    wheels = { model = BEARINGS[chosen.bearings] },
    -- How it rides, 0 to 1. Without these lines your own sliders count.
    -- truck_tightness = 0.7,
    -- wheel_hardness = 0.7,
  })
end

-- No model of your own? Color the game's parts instead, for example:
-- trucks = { tint = { 1, 0.8, 0.3 }, metal = 1, roughness = 0.25 },
-- wheels = { tint = { 0.2, 0.8, 0.8 } },

return {
  on_load = function()
    for _, key in ipairs({ "background", "tape", "cut", "gap", "bearings", "bolts" }) do
      chosen[key] = sdk.settings[key]
    end
    show()
  end,
  on_settings = function(change)
    chosen[change.key] = change.value
    show()
  end,
}
