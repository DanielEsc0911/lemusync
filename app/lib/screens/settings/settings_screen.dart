import 'package:flutter/material.dart';

import '../../design/icons.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import 'settings_section.dart';

/// Settings: the seven sections as a list. A section opens as a pushed
/// full-screen page below `LsSize.breakpointExpanded`, and as a side pane from
/// it (navigation spec, Adaptive containers); the pane list is
/// `LsSize.cardMaxWidth` wide (280 dp: "Almacenamiento" fits on one line). Same sections either way.
class SettingsScreen extends StatefulWidget {
  const SettingsScreen({super.key});

  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  SettingsSection _selected = SettingsSection.players;
  Route<void>? _route;
  SettingsSection? _routeSection;
  bool? _wasWide;

  /// Width class of the last build, for callbacks (never read MediaQuery in
  /// a tap or post-frame callback).
  bool _wide = false;

  static bool _isWide(BuildContext context) =>
      MediaQuery.sizeOf(context).width >= LsSize.breakpointExpanded;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final wide = _isWide(context);
    _wide = wide;
    final was = _wasWide;
    _wasWide = wide;
    if (was == null || was == wide) return;
    // Crossing 1200 dp keeps the user on the same section.
    if (!wide && was) {
      final section = _selected;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && !_wide) _push(section);
      });
    } else if (wide && _route != null) {
      final route = _route!;
      _selected = _routeSection ?? _selected;
      _route = null;
      _routeSection = null;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (route.isActive) route.navigator?.removeRoute(route);
      });
    }
  }

  void _push(SettingsSection section) {
    if (_route != null) return;
    final route = MaterialPageRoute<void>(
      builder: (context) => Scaffold(
        appBar: AppBar(
          title: Text(section.label(AppLocalizations.of(context))),
        ),
        body: SafeArea(child: settingsPage(section)),
      ),
    );
    _route = route;
    _routeSection = section;
    Navigator.of(context).push(route).whenComplete(() {
      if (_route == route) {
        _route = null;
        _routeSection = null;
      }
    });
  }

  void _open(SettingsSection section) {
    if (_wide) {
      setState(() => _selected = section);
    } else {
      _selected = section;
      _push(section);
    }
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final wide = _isWide(context);
    _wide = wide;
    final list = ListView(
      padding: const EdgeInsets.all(LsSpace.lg),
      children: [
        for (final s in SettingsSection.values)
          _SectionTile(
            section: s,
            selected: wide && s == _selected,
            chevron: !wide,
            onTap: () => _open(s),
          ),
      ],
    );
    // Medium and compact: the list is capped and centred like Home.
    final index = wide
        ? list
        : Align(
            alignment: Alignment.topCenter,
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                maxWidth: LsSize.breakpointMedium,
              ),
              child: list,
            ),
          );
    return Row(
      children: [
        if (wide)
          SizedBox(width: LsSize.cardMaxWidth, child: index)
        else
          Expanded(child: index),
        if (wide) ...[
          const VerticalDivider(width: LsSize.bevel),
          Expanded(
            child: Align(
              alignment: AlignmentDirectional.topStart,
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  maxWidth: LsSize.breakpointMedium,
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Padding(
                      padding: const EdgeInsets.fromLTRB(
                        LsSpace.lg,
                        LsSpace.lg,
                        LsSpace.lg,
                        0,
                      ),
                      child: Semantics(
                        header: true,
                        child: Text(
                          _selected.label(l),
                          style: LsType.title.copyWith(
                            color: Theme.of(context)
                                .extension<LsColors>()!
                                .onSurface,
                          ),
                        ),
                      ),
                    ),
                    Expanded(
                      child: KeyedSubtree(
                        key: ValueKey(_selected),
                        child: settingsPage(_selected),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ],
      ],
    );
  }
}

class _SectionTile extends StatelessWidget {
  const _SectionTile({
    required this.section,
    required this.selected,
    required this.onTap,
    required this.chevron,
  });

  final SettingsSection section;
  final bool selected;
  final VoidCallback onTap;
  final bool chevron;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    final label = section.label(AppLocalizations.of(context));
    return Semantics(
      button: true,
      selected: selected,
      label: label,
      excludeSemantics: true,
      onTap: onTap,
      child: InkWell(
        onTap: onTap,
        child: Container(
          constraints: const BoxConstraints(minHeight: LsSize.target),
          padding: const EdgeInsets.symmetric(horizontal: LsSpace.md),
          decoration: BoxDecoration(
            border: Border(
              left: BorderSide(
                color: selected ? c.accent : Colors.transparent,
                width: LsSize.focusRing,
              ),
            ),
          ),
          child: Row(
            spacing: LsSpace.md,
            children: [
              Icon(section.icon, size: LsSize.iconMd, color: c.onSurface),
              Expanded(
                child: Text(
                  label,
                  style: LsType.body.copyWith(color: c.onSurface),
                ),
              ),
              if (selected)
                Icon(LsIcons.check, size: LsSize.iconSm, color: c.accent)
              else if (chevron)
                Icon(
                  LsIcons.chevronRight,
                  size: LsSize.iconSm,
                  color: c.onSurfaceMuted,
                ),
            ],
          ),
        ),
      ),
    );
  }
}
