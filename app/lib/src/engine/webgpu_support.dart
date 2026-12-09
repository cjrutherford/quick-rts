/// What the browser will give us, as reported by the engine's WebGPU probe.
///
/// The probe cannot report whether a Chrome *flag* is set -- Chrome does not
/// expose launch flags to web content. It reports the thing that actually
/// decides whether the game runs: whether `requestAdapter()` resolves.
class WebgpuSupport {
  const WebgpuSupport({
    required this.probed,
    required this.exposed,
    required this.adapter,
    required this.fallback,
    required this.vendor,
  });

  /// False until the browser has answered. Distinct from a "no".
  final bool probed;

  /// Whether `navigator.gpu` exists at all.
  ///
  /// Not a usable signal on its own: on an unflagged Linux Chrome it is an
  /// object while every `requestAdapter()` variant returns null. A check written
  /// against this alone reports "supported" and then fails anyway.
  final bool exposed;

  /// Whether an adapter came back. This is the question that matters.
  final bool adapter;

  /// Whether the adapter reports itself as a fallback.
  ///
  /// Read as a tri-state in Rust and collapsed to false when absent, because
  /// `isFallbackAdapter` is `undefined` in the Chrome build here rather than
  /// true or false. Nothing may be worded as though we have confirmed a player is
  /// on a software path.
  final bool fallback;

  /// Adapter vendor, when the browser reports one. Often empty.
  final String vendor;

  /// Nothing is wrong: a usable WebGPU or WebGL2 adapter is available.
  bool get usable => probed && adapter;

  /// True when the browser is using the automatic WebGL2 fallback renderer.
  bool get isWebgl2Fallback => probed && adapter && vendor == 'webgl2';

  /// The browser cannot give us a GPU at all, and the renderer will never start.
  ///
  /// Only true once [probed]. Before that the answer is unknown and the UI must
  /// keep waiting rather than accuse the player's browser.
  bool get blocked => probed && !adapter;

  static const unknown = WebgpuSupport(
    probed: false,
    exposed: false,
    adapter: false,
    fallback: false,
    vendor: '',
  );

  /// Desktop builds go straight to wgpu on Vulkan and never touch the browser's
  /// WebGPU, so there is nothing to probe.
  static const notApplicable = WebgpuSupport(
    probed: true,
    exposed: true,
    adapter: true,
    fallback: false,
    vendor: 'native',
  );

  factory WebgpuSupport.fromJson(Map<String, Object?> json) {
    bool flag(String key) => json[key] == true;
    return WebgpuSupport(
      probed: flag('probed'),
      exposed: flag('exposed'),
      adapter: flag('adapter'),
      fallback: flag('fallback'),
      vendor: json['vendor'] as String? ?? '',
    );
  }

  @override
  String toString() =>
      'WebgpuSupport(probed: $probed, exposed: $exposed, '
      'adapter: $adapter, fallback: $fallback)';
}
