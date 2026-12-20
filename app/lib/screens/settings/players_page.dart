import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../connection_gate.dart';
import 'players_controller.dart';

/// Settings > Players: who plays on this repo, and a field to add one.
class PlayersPage extends StatefulWidget {
  const PlayersPage({super.key});

  @override
  State<PlayersPage> createState() => _PlayersPageState();
}

class _PlayersPageState extends State<PlayersPage> {
  PlayersController? _players;
  final _name = TextEditingController();

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _players ??= PlayersController(AppScope.of(context).link);
  }

  @override
  void dispose() {
    _players?.dispose();
    _name.dispose();
    super.dispose();
  }

  Future<void> _add() async {
    final known = AppScope.of(context).state.players;
    final ok = await _players!.add(_name.text, known);
    if (ok && mounted) _name.clear();
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final app = AppScope.of(context);
    final players = _players!;
    return ConnectionGate(
      child: ListenableBuilder(
        listenable: players,
        builder: (context, _) {
          final names = players.merged(app.state.players);
          final error = players.error;
          return ListView(
            padding: const EdgeInsets.all(LsSpace.lg),
            children: [
              Text(
                l.settingsPlayersBody,
                style: LsType.body.copyWith(color: c.onSurfaceMuted),
              ),
              const SizedBox(height: LsSpace.md),
              if (names.isEmpty)
                Text(l.settingsPlayersNone, style: LsType.body)
              else
                for (final n in names)
                  Padding(
                    padding: const EdgeInsets.symmetric(vertical: LsSpace.xs),
                    child: Semantics(
                      label: l.settingsPlayerSemantics(n),
                      excludeSemantics: true,
                      child: Text(
                        n,
                        style: LsType.body.copyWith(color: c.onSurface),
                      ),
                    ),
                  ),
              const SizedBox(height: LsSpace.lg),
              TextField(
                controller: _name,
                decoration: InputDecoration(labelText: l.setupPlayerName),
                textInputAction: TextInputAction.done,
                onSubmitted: (_) => _add(),
              ),
              const SizedBox(height: LsSpace.md),
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: FilledButton(
                  onPressed: players.busy ? null : _add,
                  child: Text(l.settingsPlayersAdd),
                ),
              ),
              if (error != null) ...[
                const SizedBox(height: LsSpace.md),
                SetupError(state: error, cli: 'lemusync players add'),
              ],
            ],
          );
        },
      ),
    );
  }
}
