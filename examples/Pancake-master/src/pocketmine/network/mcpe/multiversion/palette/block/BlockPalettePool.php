<?php

declare(strict_types=1);

namespace pocketmine\network\mcpe\multiversion\palette\block;

use pocketmine\Server;
use pocketmine\scheduler\async\AsyncTaskPromise;
use pocketmine\network\mcpe\protocol\ProtocolInfo;
use pocketmine\network\mcpe\multiversion\palette\PalettePool;

final class BlockPalettePool implements PalettePool{

    private static array $palettes = [];

    public static function init() : void{
        foreach (ProtocolInfo::ACCEPTED_PROTOCOLS as $protocol) {
            if ($protocol < ProtocolInfo::PROTOCOL_220) continue;

            $paletteClass = match (true) {
                $protocol >= ProtocolInfo::PROTOCOL_419 => BlockPalette::class,
                $protocol >= ProtocolInfo::PROTOCOL_407 => Pre419BlockPalette::class,
                $protocol >= ProtocolInfo::PROTOCOL_370 => Pre407BlockPalette::class,
                $protocol >= ProtocolInfo::PROTOCOL_360 => Pre370BlockPalette::class,
                $protocol >= ProtocolInfo::PROTOCOL_354 => Pre360BlockPalette::class,
                $protocol >= ProtocolInfo::PROTOCOL_330 => Pre354BlockPalette::class,
                $protocol >= ProtocolInfo::PROTOCOL_280 => Pre330BlockPalette::class,
                default => Pre280BlockPalette::class,
            };

            self::registerPalette(new $paletteClass($protocol));
        }
    }

    public static function getPaletteByProtocol(int $protocolVersion) : ?IBlockPalette{
        return self::$palettes[$protocolVersion] ?? null;
    }

    private static function registerPalette(IBlockPalette $palette) : void{
        Server::getInstance()->getAsyncPool()->submitClosure(
            function(IBlockPalette $palette) : IBlockPalette{
                $palette->init();

                return $palette;
            },
            [$palette]
        )->onResolve(
            function(AsyncTaskPromise $promise) : void{
                $palette = $promise->getResult();

                self::$palettes[$palette->getProtocolVersion()] = $palette;
            }
        )->onCrash(
            function(AsyncTaskPromise $promise) : void{
                \GlobalLogger::get()->logException($promise->getCrashInfo());
            }
        );
    }
}