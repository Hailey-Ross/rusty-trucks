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
  WHITE, WHITE, WHITE, SILVER, SILVER, GRAY, GRAY, CHARCOAL, CHARCOAL, BLACK, BLACK, BLACK,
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
}

local function traffic()
  local patch = { entities = {}, spawn_tables = {}, models = {}, glbs = {}, shapes = {} }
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
