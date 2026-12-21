import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../l10n/generated/app_localizations.dart';
import 'games_view.dart';

/// Search field and sort menu above the Games grid (D77). Both are
/// `LsSize.target` tall and labelled; below 560 dp they stack.
class GamesToolbar extends StatelessWidget {
  const GamesToolbar({
    super.key,
    required this.search,
    required this.searchFocus,
    required this.sort,
    required this.onQuery,
    required this.onClear,
    required this.onSort,
  });

  final TextEditingController search;
  final FocusNode searchFocus;
  final GamesSort sort;
  final ValueChanged<String> onQuery;
  final VoidCallback onClear;
  final ValueChanged<GamesSort> onSort;

  static const _stackBelow = 560.0;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final field = CallbackShortcuts(
      bindings: {const SingleActivator(LogicalKeyboardKey.escape): onClear},
      child: ListenableBuilder(
        listenable: search,
        builder: (context, _) => TextField(
          key: const ValueKey('games-search'),
          controller: search,
          focusNode: searchFocus,
          onChanged: onQuery,
          textInputAction: TextInputAction.search,
          decoration: InputDecoration(
            labelText: l.gamesSearchHint,
            prefixIcon: const Icon(Icons.search),
            suffixIcon: search.text.isEmpty
                ? null
                : IconButton(
                    key: const ValueKey('games-search-clear'),
                    tooltip: l.gamesSearchClear,
                    icon: const Icon(Icons.close),
                    onPressed: onClear,
                  ),
            constraints: const BoxConstraints(minHeight: LsSize.target),
          ),
        ),
      ),
    );
    final menu = PopupMenuButton<GamesSort>(
      key: const ValueKey('games-sort'),
      tooltip: l.gamesSortLabel,
      initialValue: sort,
      onSelected: onSort,
      itemBuilder: (context) => [
        for (final s in GamesSort.values)
          PopupMenuItem(
            value: s,
            height: LsSize.target,
            child: Text(_label(l, s)),
          ),
      ],
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: LsSize.target),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: LsSpace.sm),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            spacing: LsSpace.xs,
            children: [
              const Icon(Icons.sort),
              Flexible(
                child: Text(
                  '${l.gamesSortLabel}: ${_label(l, sort)}',
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ],
          ),
        ),
      ),
    );
    return Padding(
      padding: const EdgeInsets.fromLTRB(LsSpace.lg, LsSpace.lg, LsSpace.lg, 0),
      child: LayoutBuilder(
        builder: (context, c) => c.maxWidth < _stackBelow
            ? Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: LsSpace.sm,
                children: [
                  field,
                  Align(
                    alignment: AlignmentDirectional.centerStart,
                    child: menu,
                  ),
                ],
              )
            : Row(
                spacing: LsSpace.md,
                children: [
                  Expanded(child: field),
                  Flexible(child: menu),
                ],
              ),
      ),
    );
  }
}

String _label(AppLocalizations l, GamesSort s) => switch (s) {
  GamesSort.attention => l.gamesSortAttention,
  GamesSort.name => l.gamesSortName,
  GamesSort.synced => l.gamesSortSynced,
};
