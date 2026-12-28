// ../plugin/src/hooks/magic-context/local-files-only.ts
var LOCAL_FILES_ONLY_REFUSAL = "Not executed: this task reads only local files. Use a path inside the project.";
var ANY_ARGUMENT_TOOLS = new Set(["aft_outline", "aft_zoom"]);
var PATH_ARGUMENTS = {
  read: ["path", "filePath", "file_path"],
  aft_search: ["path"],
  grep: ["path"],
  glob: ["path"],
  find: ["path"],
  ls: ["path"]
};
var MAX_DEPTH = 8;
var SCHEME = /^[a-z][a-z0-9+.-]+:\/\//i;
var SCHEME_WITHOUT_SLASHES = /^(?:https?|data|javascript|urn):/i;
var WEB_HOST = /^www\.[^\\/.]+\.[^\\/]/i;
var NETWORK_PATH = /^[\\/]{2}[^\\/\s]/;
var LONG_DRIVE_PATH = /^[\\/]{2}\?[\\/][a-z]:/i;
function isRemoteAddress(value) {
  const address = value.replace(/[\t\r\n]/g, "").replace(/^[\s"@:]+/, "");
  if ([SCHEME, SCHEME_WITHOUT_SLASHES, WEB_HOST].some((form) => form.test(address)))
    return true;
  return NETWORK_PATH.test(address) && !LONG_DRIVE_PATH.test(address);
}
function parsedJsonText(value) {
  if (!/^\s*[[{]/.test(value))
    return;
  try {
    return JSON.parse(value);
  } catch {
    return;
  }
}
function namesRemoteAddress(value, depth = 0) {
  if (depth > MAX_DEPTH)
    return true;
  if (typeof value === "string") {
    if (isRemoteAddress(value))
      return true;
    const parsed = parsedJsonText(value);
    return parsed !== undefined && namesRemoteAddress(parsed, depth + 1);
  }
  if (value === null || typeof value !== "object")
    return false;
  return Object.values(value).some((item) => namesRemoteAddress(item, depth + 1));
}
function pathAndItsParts(value) {
  return typeof value === "string" ? [value, ...value.split(/[;,\s]+/)] : value;
}
function remoteAddressRefusal(tool, args) {
  const input = typeof args === "string" ? parsedJsonText(args) : args;
  if (input === null || typeof input !== "object")
    return;
  let targets;
  if (ANY_ARGUMENT_TOOLS.has(tool))
    targets = input;
  else if (Object.hasOwn(PATH_ARGUMENTS, tool))
    targets = PATH_ARGUMENTS[tool]?.map((name) => pathAndItsParts(input[name]));
  return namesRemoteAddress(targets) ? LOCAL_FILES_ONLY_REFUSAL : undefined;
}

export { remoteAddressRefusal };
