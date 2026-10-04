import 'package:flutter/material.dart';

/// Shared visual constants and small widgets.
///
/// The palette is deliberately central: the Rust shader, the Flutter minimap
/// and the 2D canvas painter all encode the same elevation bands, and drift
/// between them is what made the minimap display a transposed map.

abstract final class StudioColors {
  static const background = Color(0xFF0F0F11);
  static const panel = Color(0xFF141416);
  static const panelAlt = Color(0xFF1A1A1E);
  static const surface = Color(0xFF18181C);
  static const surfaceAlt = Color(0xFF1E1E24);
  static const sunken = Color(0xFF0C0C0E);
  static const border = Color(0xFF2D2D38);
  static const borderStrong = Color(0xFF374151);
  static const violet = Color(0xFF8B5CF6);
  static const violetSoft = Color(0xFFA78BFA);
  static const violetWash = Color(0xFF1E1B4B);
  static const teal = Color(0xFF06B6D4);
  static const emerald = Color(0xFF34D399);
  static const amber = Color(0xFFFBBF24);
  static const cyan = Color(0xFF38BDF8);
  static const crimson = Color(0xFFEF4444);
  static const purple = Color(0xFFA855F7);
  static const textPrimary = Color(0xFFE5E7EB);
  static const textMuted = Color(0xFF9CA3AF);
}

ThemeData buildStudioTheme() {
  return ThemeData(
    brightness: Brightness.dark,
    primaryColor: StudioColors.violet,
    scaffoldBackgroundColor: StudioColors.background,
    colorScheme: const ColorScheme.dark(
      primary: StudioColors.violet,
      secondary: StudioColors.teal,
      surface: StudioColors.surface,
      error: StudioColors.crimson,
    ),
    cardTheme: CardThemeData(
      color: StudioColors.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(8),
        side: const BorderSide(color: StudioColors.border, width: 1),
      ),
    ),
    textTheme: const TextTheme(
      titleMedium: TextStyle(
        color: Colors.white,
        fontWeight: FontWeight.bold,
        letterSpacing: 0.5,
      ),
      bodyMedium: TextStyle(color: StudioColors.textMuted, fontSize: 13),
    ),
  );
}

/// Small caps heading used throughout the panels.
class SectionHeader extends StatelessWidget {
  const SectionHeader(this.title, {super.key});

  final String title;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          title.toUpperCase(),
          style: const TextStyle(
            fontSize: 10,
            fontWeight: FontWeight.bold,
            letterSpacing: 0.8,
            color: StudioColors.teal,
          ),
        ),
        const SizedBox(height: 2),
        const Divider(color: StudioColors.border, height: 1),
      ],
    );
  }
}
