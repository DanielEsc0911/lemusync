import 'package:flutter/material.dart';

import '../design/tokens/size.g.dart';
import '../l10n/generated/app_localizations.dart';
import 'app_scope.dart';
import 'destination.dart';
import 'shortcuts.dart';

/// The destinations the shell shows, in navigation order. A screen task
/// appends its destination when it lands (F2: no placeholder tab ever).
const List<Destination> builtDestinations = [
  Destination.home,
  Destination.games,
  Destination.activity,
  Destination.devices,
  Destination.settings,
];

/// [d] if it is built, else Home (links and shortcuts never reach a
/// destination that is not there).
Destination builtOrHome(Destination d, [List<Destination>? built]) =>
    (built ?? builtDestinations).contains(d) ? d : Destination.home;

/// The destinations as bottom bar, rail or sidebar by width (navigation.md,
/// Adaptive containers). Only the active body is built.
class AppShell extends StatefulWidget {
  const AppShell({
    super.key,
    required this.current,
    this.built = builtDestinations,
    required this.onSelect,
    required this.body,
  });

  final Destination current;

  /// The destinations to show; the default is [builtDestinations].
  final List<Destination> built;
  final ValueChanged<Destination> onSelect;
  final Widget body;

  @override
  State<AppShell> createState() => _AppShellState();
}

class _AppShellState extends State<AppShell> {
  final _find = FindRequests();

  /// Reparents the body between the bar and rail layouts so crossing
  /// 600 dp keeps its state (an open game detail, scroll, focus).
  final _bodyKey = GlobalKey();

  @override
  void dispose() {
    _find.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final current = widget.current;
    final built = widget.built;
    final onSelect = widget.onSelect;
    final l10n = AppLocalizations.of(context);
    final width = MediaQuery.sizeOf(context).width;
    assert(built.contains(current), '$current is not in the built list');
    final index = built.indexOf(current);
    void select(int i) => onSelect(built[i]);
    final content = FocusTraversalOrder(
      key: _bodyKey,
      order: const NumericFocusOrder(1),
      child: FocusTraversalGroup(
        child: FindScope(requests: _find, child: widget.body),
      ),
    );

    final Widget layout;
    if (width < LsSize.breakpointMedium) {
      layout = Column(
        children: [
          Expanded(child: content),
          FocusTraversalOrder(
            order: const NumericFocusOrder(0),
            child: NavigationBar(
              selectedIndex: index,
              onDestinationSelected: select,
              destinations: [
                for (final d in built)
                  NavigationDestination(
                    icon: Icon(d.icon),
                    label: d.label(l10n),
                  ),
              ],
            ),
          ),
        ],
      );
    } else {
      final extended = width >= LsSize.breakpointExpanded;
      layout = Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          FocusTraversalOrder(
            order: const NumericFocusOrder(0),
            child: NavigationRail(
              extended: extended,
              labelType: extended
                  ? NavigationRailLabelType.none
                  : NavigationRailLabelType.all,
              selectedIndex: index,
              onDestinationSelected: select,
              destinations: [
                for (final d in built)
                  NavigationRailDestination(
                    icon: Icon(d.icon),
                    label: Text(d.label(l10n)),
                  ),
              ],
            ),
          ),
          Expanded(child: content),
        ],
      );
    }

    return Shortcuts(
      shortcuts: {
        ...destinationShortcuts(built),
        ...syncShortcuts,
        ...findShortcuts(),
      },
      child: Actions(
        actions: {
          SyncNowIntent: CallbackAction<SyncNowIntent>(
            onInvoke: (_) {
              // No-op unless the daemon is up; never an error dialog.
              final c = AppScope.maybeRead(context);
              if (c != null && c.state.online) c.syncNow();
              return null;
            },
          ),
          FindIntent: CallbackAction<FindIntent>(
            onInvoke: (_) {
              if (current == Destination.games) _find.request();
              return null;
            },
          ),
          DestinationIntent: CallbackAction<DestinationIntent>(
            onInvoke: (intent) {
              onSelect(intent.destination);
              return null;
            },
          ),
        },
        child: FocusTraversalGroup(
          policy: OrderedTraversalPolicy(),
          child: Focus(
            autofocus: true,
            skipTraversal: true,
            child: Scaffold(body: layout),
          ),
        ),
      ),
    );
  }
}
