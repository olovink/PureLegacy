<?php

declare(strict_types=1);

namespace pocketmine\network\mcpe\multiversion\palette\block;

use pocketmine\block\BlockIds;
use pocketmine\nbt\NBT;
use pocketmine\nbt\NetworkLittleEndianNBTStream;
use pocketmine\nbt\tag\CompoundTag;
use pocketmine\nbt\tag\ListTag;
use pocketmine\network\mcpe\NetworkBinaryStream;
use pocketmine\network\mcpe\multiversion\palette\util\PaletteUtils;
use Symfony\Component\Filesystem\Path;
use const pocketmine\RESOURCE_PATH;

class Pre354BlockPalette extends Pre330BlockPalette{

    public function init() : void{
		/** @var mixed[] $runtimeIdMap */
		$runtimeIdMap = $this->getRuntimeIdMap();
		$legacyIdMap = $this->getLegacyIdMap();
		foreach($runtimeIdMap as $k => $obj){
			//this has to use the json offset to make sure the mapping is consistent with what we send over network, even though we aren't using all the entries
			if(!isset($legacyIdMap[$obj["name"]])){
				continue;
			}
			$this->registerMapping($k, $legacyIdMap[$obj["name"]], $obj["data"]);
		}

		$stream = new NetworkBinaryStream();
		$stream->putUnsignedVarInt(count($runtimeIdMap));
		foreach($runtimeIdMap as $v){
			$stream->putString($v["name"]);
			$stream->putLShort($v["data"]);
		}
		$this->encodedPalette = $stream->getBuffer();
	}

	protected function getLegacyIdMap() : ?array{
		$file = $this->readDataForProtocol(Path::join(RESOURCE_PATH, "vanilla/palette/block_id_map%d.json"));

		return $file !== null ? json_decode($file, true) : null;
	}
}