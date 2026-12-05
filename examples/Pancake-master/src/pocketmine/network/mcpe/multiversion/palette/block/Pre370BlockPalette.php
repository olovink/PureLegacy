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
use const pocketmine\RESOURCE_PATH;

class Pre370BlockPalette extends Pre360BlockPalette{

    public function init() : void{
		$legacyIdMap = $this->getLegacyIdMap();

		$compressedTable = $this->getRuntimeIdMap();
		$decompressed = [];

		foreach($compressedTable as $prefix => $entries){
			foreach($entries as $shortStringId => $states){
				foreach($states as $state){
				    $name = "$prefix:$shortStringId";
					$decompressed[] = [
						"name" => $name,
						"data" => $state,
						"legacy_id" => $legacyIdMap[$name]
					];
				}
			}
		}
		$this->bedrockKnownStates = PaletteUtils::randomizeTable($decompressed);

		foreach($this->bedrockKnownStates as $k => $obj){
			if($obj["data"] > 15){
				//TODO: in 1.12 they started using data values bigger than 4 bits which we can't handle right now
				continue;
			}
			//this has to use the json offset to make sure the mapping is consistent with what we send over network, even though we aren't using all the entries
			$this->registerMapping($k, $obj["legacy_id"], $obj["data"]);
		}

		$stream = new NetworkBinaryStream();
		$stream->putUnsignedVarInt(count($this->bedrockKnownStates));
		foreach($this->bedrockKnownStates as $v){
			$stream->putString($v["name"]);
			$stream->putLShort($v["data"]);
			$stream->putLShort($v["legacy_id"]);
		}
		$this->encodedPalette = $stream->getBuffer();
	}
}