// A script inside the plugin package. It must never be handed to a renderer:
// `icons.js` refuses any source that is not a picture format.
module.exports = { neverLoaded: true };
