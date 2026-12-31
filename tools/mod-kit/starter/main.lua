-- STARTER_NAME: a starter mod. Change it, save, then pick "Reload from disk" for this mod in the game's mod menu.
-- Everything a mod can do starts with "sdk.": see the sdk folder.

local function show(message)
  sdk.log("STARTER_NAME: " .. message)  -- ends up in the game's log
end

return {
  on_load = function() show(sdk.settings.greeting) end,
  on_settings = function(change)
    if change.key == "greeting" then show(change.value) end
  end,
}
