-- Links work on GitHub as they are written. For the PDF:
--   03-helm.md#anchor   another chapter of the manual: the place in the same PDF
--   keda.md             another document of the directory: its PDF
--   ../../path          a file of the repository: its page on GitHub
local REPO = "https://github.com/git001/k8s-scale-app-rs/blob/main/"

function Link(el)
  local target = el.target
  if target:match("^%d%d%-[%w-]+%.md") then
    local anchor = target:match("#.+$")
    if not anchor then
      error("link to the chapter " .. target .. " needs an #anchor")
    end
    el.target = anchor
  else
    el.target = target:gsub("^([%w_-]+)%.md", "%1.pdf"):gsub("^%.%./%.%./", REPO)
  end
  return el
end
