<?php

declare(strict_types=1);

namespace pocketmine\network\mcpe\multiversion\palette;

interface PalettePool{

    public static function init() : void;

    public static function getPaletteByProtocol(int $protocolVersion) : ?Palette;
}