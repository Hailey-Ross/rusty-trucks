-- BetterCarsExample: new cars in the city traffic.
-- To add a car: put its two GLB files in this folder, copy a block in CARS and change the numbers.
-- Positions are meters from the middle of the car on the ground: { left, up, forward }.

local FOLDER = "mods://BetterCarsExample/"

-- Paint colors (red, green, blue, 0 to 1). A color listed more than once is seen more often.
-- The game multiplies them with the paint texture: the blue channel, about 153 of 255 on open panels
-- and darker in gaps and under the car, so the shading of the body is painted in.
local WHITE, SILVER, BLACK = { 0.91, 0.91, 0.92 }, { 0.71, 0.72, 0.74 }, { 0.08, 0.09, 0.10 }
local GRAY, CHARCOAL = { 0.54, 0.56, 0.58 }, { 0.33, 0.35, 0.37 }
local COLORS = {
  WHITE, WHITE, SILVER, GRAY, CHARCOAL, BLACK, BLACK,
  { 0.85, 0.84, 0.80 }, -- cream
  { 0.16, 0.15, 0.13 }, -- dark brown
  { 0.11, 0.18, 0.32 }, -- navy
  { 0.14, 0.31, 0.55 },  -- blue
  { 0.31, 0.53, 0.72 }, -- sky blue
  { 0.50, 0.66, 0.77 }, -- pale blue
  { 0.07, 0.20, 0.23 }, -- petrol
  { 0.12, 0.43, 0.42 }, -- teal
  { 0.12, 0.23, 0.16 }, -- dark green
  { 0.30, 0.36, 0.23 }, -- olive
  { 0.49, 0.54, 0.42 }, -- sage
  { 0.42, 0.08, 0.12 }, -- wine
  { 0.66, 0.11, 0.13 }, -- red
  { 0.78, 0.21, 0.17 }, -- bright red
  { 0.78, 0.35, 0.12 }, -- orange
  { 0.85, 0.59, 0.16 }, -- amber
  { 0.85, 0.75, 0.29 }, -- yellow
  { 0.43, 0.27, 0.19 },  -- brown
  { 0.63, 0.54, 0.42 },  -- tan
  { 0.29, 0.17, 0.31 },  -- plum
  { 0.55, 0.44, 0.59 }, -- lilac
}

-- Paint finishes: 1 is glossy, 0 is matte. Each car picks one, as it picks its color.
local FINISHES = { 1, 1, 0.4, 0 }

-- How the paint takes light. The body paint of all four cars carries this name (Blender custom property `attrib_material`).
-- Less sun and more shade light keep the color; a small, sharp glint and softer reflections make it shine.
local PAINT = {
  ["bettercars.paint"] = {
    base = "character.livingworld_vehicles",
    sunlight = { 0.25, 0.24, 0.21 }, shade = 0.6, -- the game's cars: 1.5, 1.4, 1.2 and 0.3
    glint = { 7, 6.5, 5.5 }, glint_sharpness = 80, reflection_edge = 2.5,
  },
}

-- What the paint reflects: a soft daylight sky, six square pictures stacked (right, left, up, down, front, back).
-- The body paint asks for it by name (custom property `environment`).
local SKIES = { ["bettercars.sky"] = FOLDER .. "sky.png" }

local CARS = {
  bettercars_sedan = {
    category = "sedans",        -- the kind of traffic it replaces
    like = "sedan01",           -- the game's car it drives and sounds like
    record = "vehicle_sedan01", -- and that car's model record
    glb = "sedan.glb",
    collision = "sedan_collision.glb",
    bounds = { { -1.036, 0, -2.484 }, { 1.036, 1.44, 2.239 } },
    wheel_radius = 0.331,
    -- The edge a skater can hold on to, and the edges a board can grind. They lie on the collision body.
    grab_edge = { { 0.68, 1.006, -2.365 }, { 0.34, 1.006, -2.365 }, { 0, 1.006, -2.365 }, { -0.34, 1.006, -2.365 }, { -0.68, 1.006, -2.365 } },
    grind_edges = {
      { { 0.615, 1.427, 0.13 }, { 0.615, 1.427, -0.955 } },    -- roof, left
      { { -0.615, 1.427, 0.13 }, { -0.615, 1.427, -0.955 } },  -- roof, right
      { { 0.677, 0.765, 2.115 }, { -0.677, 0.765, 2.115 } },   -- hood
      { { 0.68, 1.006, -2.365 }, { -0.68, 1.006, -2.365 } },   -- trunk
    },
  },
  bettercars_wagon = {
    category = "sedans",
    like = "sedan02",
    record = "vehicle_sedan02",
    glb = "wagon.glb",
    collision = "wagon_collision.glb",
    bounds = { { -1.036, 0, -2.487 }, { 1.036, 1.431, 2.302 } },
    wheel_radius = 0.328,
    grab_edge = { { 0.64, 1.008, -2.324 }, { 0.32, 1.008, -2.388 }, { 0, 1.008, -2.399 }, { -0.32, 1.008, -2.388 }, { -0.64, 1.008, -2.324 } },
    grind_edges = {
      { { 0.603, 1.377, -0.13 }, { 0.603, 1.393, -0.8 }, { 0.603, 1.385, -1.47 }, { 0.603, 1.362, -1.84 } }, -- roof, left
      { { -0.603, 1.377, -0.13 }, { -0.603, 1.393, -0.8 }, { -0.603, 1.385, -1.47 }, { -0.603, 1.362, -1.84 } }, -- roof, right
      { { 0.59, 0.772, 2.001 }, { 0.32, 0.727, 2.171 }, { 0, 0.726, 2.187 }, { -0.32, 0.727, 2.171 }, { -0.59, 0.772, 2.001 } }, -- hood
      { { 0.64, 1.008, -2.324 }, { 0.32, 1.008, -2.388 }, { 0, 1.008, -2.399 }, { -0.32, 1.008, -2.388 }, { -0.64, 1.008, -2.324 } }, -- rear edge
    },
  },
  bettercars_hatch = {
    category = "hatchbacks",
    like = "hatchback01",
    record = "vehicle_hatchback01",
    glb = "hatch.glb",
    collision = "hatch_collision.glb",
    bounds = { { -1.036, 0, -2.158 }, { 1.036, 1.435, 2.313 } },
    wheel_radius = 0.325,
    grab_edge = { { 0.62, 1.009, -1.971 }, { 0.31, 1.009, -2.044 }, { 0, 1.009, -2.057 }, { -0.31, 1.009, -2.044 }, { -0.62, 1.009, -1.971 } },
    grind_edges = {
      { { 0.589, 1.352, -0.018 }, { 0.589, 1.358, -1.06 } }, -- roof, left
      { { -0.589, 1.352, -0.018 }, { -0.589, 1.358, -1.06 } }, -- roof, right
      { { 0.535, 0.749, 2.135 }, { -0.535, 0.749, 2.135 } }, -- hood
      { { 0.62, 1.009, -1.971 }, { -0.62, 1.009, -1.971 } }, -- rear edge
    },
  },
  bettercars_suv = {
    category = "suvs",
    like = "suv01",
    record = "vehicle_suv01",
    glb = "suv.glb",
    collision = "suv_collision.glb",
    bounds = { { -1.056, 0, -2.406 }, { 1.056, 1.654, 2.314 } },
    wheel_radius = 0.371,
    grab_edge = { { 0.67, 1.125, -2.311 }, { 0.335, 1.125, -2.311 }, { 0, 1.125, -2.311 }, { -0.335, 1.125, -2.311 }, { -0.67, 1.125, -2.311 } },
    grind_edges = {
      { { 0.61, 1.575, -0.03 }, { 0.61, 1.574, -1.3 } }, -- roof, left
      { { -0.61, 1.575, -0.03 }, { -0.61, 1.574, -1.3 } }, -- roof, right
      { { 0.67, 0.888, 2.165 }, { -0.67, 0.888, 2.165 } }, -- hood
      { { 0.67, 1.125, -2.311 }, { -0.67, 1.125, -2.311 } }, -- rear edge
    },
  },
}

local function traffic()
  local patch = { entities = {}, spawn_tables = {}, models = {}, glbs = {}, shapes = {}, materials = PAINT, environments = SKIES }
  for name, car in pairs(CARS) do
    patch.entities[name] = car.like
    patch.models[name] = name
    patch.glbs[name] = FOLDER .. car.glb
    patch.shapes[name] = {
      base = car.record, bounds = car.bounds, wheel_radius = car.wheel_radius, collision = FOLDER .. car.collision,
      grab_edge = car.grab_edge, grind_edges = car.grind_edges, colors = COLORS, finishes = FINISHES,
    }
    local list = patch.spawn_tables[car.category] or {}
    list[#list + 1] = name
    patch.spawn_tables[car.category] = list
  end
  return patch
end

-- The game takes the cars out again when the mod is turned off.
return {
  on_load = function()
    sdk.world.set_tuning("vehicles", traffic())
  end,
}
