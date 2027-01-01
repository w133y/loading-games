package com.w1z4r_d.loadinggames.early;

import java.nio.file.Path;
import java.util.List;
import net.minecraftforge.fml.loading.FMLPaths;
import net.minecraftforge.fml.loading.progress.StartupNotificationManager;

final class ForgeLauncher extends EarlyWindowLauncher {
    @Override
    public Path gameDir() {
        return FMLPaths.GAMEDIR.get();
    }

    @Override
    public Path configDir() {
        return FMLPaths.CONFIGDIR.get();
    }

    @Override
    List<Bar> bars() {
        return StartupNotificationManager.getCurrentProgress().stream()
                .map(bar -> new Bar(bar.name(), bar.label().getText(), bar.current(), bar.steps(), bar.progress()))
                .toList();
    }

    @Override
    boolean failed() {
        return ModErrors.exist();
    }
}
