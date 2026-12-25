{{flutter_js}}
{{flutter_build_config}}

// Keep game and Studio launches independent of a third-party CDN. Resolve
// against the configured base path, including nested campaign deployments.
_flutter.loader.load({
  config: { canvasKitBaseUrl: new URL('canvaskit/', document.baseURI).href },
});
