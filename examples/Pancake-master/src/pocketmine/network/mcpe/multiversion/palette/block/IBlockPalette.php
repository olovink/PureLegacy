<?php

declare(strict_types=1);

namespace pocketmine\network\mcpe\multiversion\palette\block;

use pocketmine\network\mcpe\multiversion\palette\Palette;

interface IBlockPalette extends Palette{

    public function toStaticRuntimeId(int $id, int $meta = 0) : int;
    
    public function fromStaticRuntimeId(int $runtimeId) : array;

}