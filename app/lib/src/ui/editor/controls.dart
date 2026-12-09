import 'package:flutter/material.dart';

import '../../rust/bridge.dart/api.dart';
import '../shared.dart';

/// Shared inputs and row widgets for the editor panels.

/// Header for the map payload text box, which names the expected format so the
/// 400-character puzzle of the previous UI is not repeated.
const String mapFormatHint = 'RTSMAP2';

InputDecoration studioInputDecoration(String hint, {double fontSize = 11}) {
  return InputDecoration(
    isDense: true,
    hintText: hint,
    hintStyle: TextStyle(fontSize: fontSize, color: StudioColors.textMuted),
    filled: true,
    fillColor: StudioColors.surface,
    contentPadding: const EdgeInsets.symmetric(horizontal: 8, vertical: 8),
    border: OutlineInputBorder(
      borderRadius: BorderRadius.circular(6),
      borderSide: const BorderSide(color: StudioColors.border),
    ),
  );
}

/// Compact full-width action button used throughout the left panel.
class ActionButton extends StatelessWidget {
  const ActionButton({
    required this.icon,
    required this.label,
    required this.onPressed,
    this.color,
    super.key,
  });

  final IconData icon;
  final String label;
  final VoidCallback onPressed;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    return ElevatedButton.icon(
      onPressed: onPressed,
      icon: Icon(icon, size: 14),
      label: Text(
        label,
        style: const TextStyle(fontSize: 10),
        overflow: TextOverflow.ellipsis,
      ),
      style: ElevatedButton.styleFrom(
        backgroundColor: color ?? StudioColors.surfaceAlt,
        foregroundColor: Colors.white,
        padding: const EdgeInsets.symmetric(vertical: 8),
      ),
    );
  }
}

/// One row in the entity hierarchy list.
class UnitRow extends StatelessWidget {
  const UnitRow({required this.unit, required this.onTap, super.key});

  final UnitBridge unit;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final color = Color.fromARGB(
      255,
      (unit.colorR * 255).clamp(0, 255).toInt(),
      (unit.colorG * 255).clamp(0, 255).toInt(),
      (unit.colorB * 255).clamp(0, 255).toInt(),
    );
    final hex = unit.id.toRadixString(16);
    final shortId = hex.length <= 4 ? hex : hex.substring(hex.length - 4);

    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: InkWell(
        onTap: onTap,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
          decoration: BoxDecoration(
            color: unit.isSelected ? StudioColors.violetWash : StudioColors.surface,
            borderRadius: BorderRadius.circular(4),
            border: Border.all(
              color: unit.isSelected ? StudioColors.violet : StudioColors.border,
            ),
          ),
          child: Row(
            children: [
              Container(
                width: 8,
                height: 8,
                decoration: BoxDecoration(color: color, shape: BoxShape.circle),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  unit.defId.isNotEmpty
                      ? '${unit.defId.replaceAll('_', ' ')} #$shortId'
                      : 'Unit #$shortId',
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11,
                    fontWeight: unit.isSelected ? FontWeight.bold : FontWeight.normal,
                    color: unit.isSelected ? Colors.white : StudioColors.textPrimary,
                  ),
                ),
              ),
              const SizedBox(width: 6),
              Text(
                '(${unit.x.toStringAsFixed(1)}, ${unit.y.toStringAsFixed(1)})',
                style: const TextStyle(fontSize: 10, fontFamily: 'monospace'),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
