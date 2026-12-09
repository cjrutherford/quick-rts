import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../engine/webgpu_support.dart';
import '../shared.dart';

/// Explains how to give the browser a GPU, in place of a spinner that never ends.
///
/// Shown only when the renderer failed *and* the browser reported no adapter.
/// Both halves matter: a renderer failure with a working adapter is some other
/// fault, and showing this then would send the player to fix a setting that is
/// already correct.
///
/// The page cannot send anyone to `chrome://flags` -- Chrome refuses web-initiated
/// navigation to that scheme, verified four ways -- so the address is offered for
/// copying instead. That is the workaround for not being able to deep link, and it
/// is why the address is presented as something to paste rather than something to
/// click.
class WebgpuWalkthrough extends StatelessWidget {
  const WebgpuWalkthrough({
    super.key,
    required this.support,
    required this.failure,
    required this.onRecheck,
    required this.rechecking,
  });

  final WebgpuSupport support;

  /// The engine's own words, shown verbatim under the advice.
  ///
  /// Included because a player who has followed every step and still sees a
  /// problem needs something to quote in a bug report, and "it didn't work" is
  /// not that.
  final String failure;

  final Future<void> Function() onRecheck;
  final bool rechecking;

  /// The page's own address, so the launch command points back at the run the
  /// player is already looking at rather than at a hardcoded host that is only
  /// correct on the machine that wrote it.
  String get _address => Uri.base.toString();

  @override
  Widget build(BuildContext context) {
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(20),
          child: Container(
            padding: const EdgeInsets.all(18),
            decoration: BoxDecoration(
              color: StudioColors.panel,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: StudioColors.amber, width: 1),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Row(
                  children: [
                    const Icon(
                      Icons.warning_amber_rounded,
                      size: 18,
                      color: StudioColors.amber,
                    ),
                    const SizedBox(width: 8),
                    Text('This build needs WebGPU', style: _title),
                  ],
                ),
                const SizedBox(height: 10),
                Text(_reason, style: _body),
                const SizedBox(height: 16),
                _step(
                  context,
                  1,
                  'Open chrome://flags',
                  'Copy the address below and paste it into your browser bar.',
                ),
                _step(
                  context,
                  2,
                  'Turn on Experimental WebGPU support',
                  'That is the only setting required. No Vulkan flags, no command line.',
                ),
                _step(
                  context,
                  3,
                  'Restart your browser, then reload this page',
                  'The setting does not apply to a tab that is already open.',
                ),
                const SizedBox(height: 14),
                _AddressCopy(),
                const SizedBox(height: 14),
                Text('For the full experience', style: _section),
                const SizedBox(height: 6),
                Text(
                  'One setting makes the game run. If it runs slowly, or the '
                  'browser picked a software renderer, launching the browser '
                  'directly with hardware WebGPU forced on gives the real thing:\n\n'
                  'google-chrome --enable-unsafe-webgpu '
                  '--enable-features=Vulkan --use-vulkan $_address',
                  style: _mono,
                ),
                const SizedBox(height: 10),
                Text(
                  'A software renderer also works, and is slower. Chrome only '
                  'offers it when asked: add --use-webgpu-adapter=swiftshader.',
                  style: _body,
                ),
                const SizedBox(height: 16),
                Text('Engine said: $failure', style: _quote),
                const SizedBox(height: 14),
                Row(
                  children: [
                    OutlinedButton.icon(
                      onPressed: rechecking ? null : () => onRecheck(),
                      icon: rechecking
                          ? const SizedBox(
                              width: 12,
                              height: 12,
                              child: CircularProgressIndicator(strokeWidth: 2),
                            )
                          : const Icon(Icons.refresh, size: 14),
                      label: Text(rechecking ? 'Checking' : 'Check again'),
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Text(
                        'Already restarted? Use this instead of reloading.',
                        style: _body,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  /// What to tell the player, in terms of what the browser actually said.
  ///
  /// Not the same message in every case, because the remedies differ. A browser
  /// with no `navigator.gpu` at all and a browser whose adapter request comes
  /// back empty are both "no GPU" but they are not the same situation, and the
  /// player can tell us which one they have from the text.
  String get _reason {
    if (!support.exposed) {
      return 'This browser does not expose WebGPU at all. On Linux, Chrome '
          'ships with it switched off.';
    }
    return 'This browser has WebGPU switched on but cannot find a usable GPU '
        'adapter, so the renderer cannot start. One setting in chrome://flags '
        'is enough to fix it.';
  }

  Widget _step(BuildContext context, int n, String title, String detail) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Container(
            width: 18,
            height: 18,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: StudioColors.panelAlt,
              borderRadius: BorderRadius.circular(9),
              border: Border.all(color: StudioColors.borderStrong),
            ),
            child: Text('$n', style: _stepNum),
          ),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(title, style: _stepTitle),
                const SizedBox(height: 2),
                Text(detail, style: _body),
              ],
            ),
          ),
        ],
      ),
    );
  }

  static final _title = const TextStyle(
    color: Colors.white,
    fontSize: 15,
    fontWeight: FontWeight.w700,
  );
  static final _section = const TextStyle(
    color: Colors.white,
    fontSize: 13,
    fontWeight: FontWeight.w700,
  );
  static final _stepTitle = const TextStyle(
    color: Colors.white,
    fontSize: 13,
    fontWeight: FontWeight.w600,
  );
  static final _stepNum = const TextStyle(
    color: StudioColors.textPrimary,
    fontSize: 11,
    fontWeight: FontWeight.w700,
  );
  static final _body = const TextStyle(
    color: StudioColors.textMuted,
    fontSize: 12,
    height: 1.45,
  );
  static final _quote = const TextStyle(
    color: StudioColors.textMuted,
    fontSize: 11,
    height: 1.4,
  );
  static final _mono = TextStyle(
    color: StudioColors.textPrimary,
    fontSize: 11,
    height: 1.5,
    fontFamily: 'monospace',
  );
}

/// The address, with a copy button.
///
/// A page cannot navigate to `chrome://flags` -- Chrome blocks it from web
/// content -- so the only thing that can be offered is the text to paste.
class _AddressCopy extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      decoration: BoxDecoration(
        color: StudioColors.panelAlt,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: StudioColors.borderStrong),
      ),
      child: Row(
        children: [
          Expanded(child: Text('chrome://flags', style: WebgpuWalkthrough._mono)),
          TextButton.icon(
            onPressed: () async {
              await Clipboard.setData(const ClipboardData(text: 'chrome://flags'));
              if (context.mounted) {
                ScaffoldMessenger.of(context).showSnackBar(
                  const SnackBar(
                    content: Text('Copied. Paste it into your browser bar.'),
                    duration: Duration(seconds: 3),
                  ),
                );
              }
            },
            icon: const Icon(Icons.copy, size: 13),
            label: const Text('Copy'),
          ),
        ],
      ),
    );
  }
}
