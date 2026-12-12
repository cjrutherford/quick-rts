import 'package:flutter/material.dart';

/// Original artwork from tools/icons. Labels come from the surrounding control.
enum Insignia {
  citadel,
  gold,
  aether,
  swarm,
  headquarters,
  barracks,
  supplyDepot,
  refinery,
  tower,
  worker,
  infantry,
  scout,
  techWeapon,
  tank,
  paladin;

  String get asset {
    final file = switch (this) {
      supplyDepot => 'supply_depot',
      techWeapon => 'tech_weapon',
      _ => name,
    };
    return 'assets/insignia/$file.png';
  }

  Widget image(double size) => Image.asset(
    asset,
    width: size,
    height: size,
    excludeFromSemantics: true,
    filterQuality: FilterQuality.medium,
  );

  /// Authored units without a matching emblem keep their full text label.
  static Widget label(String defId, Widget text, {bool enabled = true}) {
    final icon = switch (defId) {
      'vanguard_headquarters' => headquarters,
      'vanguard_barracks' => barracks,
      'vanguard_supply_depot' => supplyDepot,
      'vanguard_refinery' => refinery,
      'vanguard_tower' => tower,
      'vanguard_worker' => worker,
      'vanguard_infantry' => infantry,
      'vanguard_scout' => scout,
      'vanguard_tech_weapon' => techWeapon,
      'vanguard_tank' => tank,
      'vanguard_paladin' => paladin,
      _ => null,
    };
    if (icon == null) return text;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Opacity(opacity: enabled ? 1 : 0.5, child: icon.image(18)),
        const SizedBox(width: 6),
        Flexible(child: text),
      ],
    );
  }
}
