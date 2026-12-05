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

class Pre360BlockPalette extends Pre354BlockPalette{

	protected ?array $bedrockKnownStates = null;

    public function init() : void{
		$legacyIdMap = json_decode(file_get_contents(RESOURCE_PATH . "/vanilla/palette/block_id_map354.json"), true);

		$compressedTable = json_decode(file_get_contents(RESOURCE_PATH . "/vanilla/palette/354/BlockPalette.json"), true);
		$decompressed = [];

		foreach($compressedTable as $prefix => $entries){
			foreach($entries as $shortStringId => $states){
				foreach($states as $state){
					$decompressed[] = [
						"name" => "$prefix:$shortStringId",
						"data" => $state
					];
				}
			}
		}
		$this->bedrockKnownStates = PaletteUtils::randomizeTable($decompressed);

		foreach($this->bedrockKnownStates as $k => $obj){
			//this has to use the json offset to make sure the mapping is consistent with what we send over network, even though we aren't using all the entries
			if(!isset($legacyIdMap[$obj["name"]])){
				continue;
			}
			$this->registerMapping($k, $legacyIdMap[$obj["name"]], $obj["data"]);
		}

		$stream = new NetworkBinaryStream();
		$stream->putUnsignedVarInt(count($this->bedrockKnownStates));
		foreach($this->bedrockKnownStates as $v){
			$stream->putString($v["name"]);
			$stream->putLShort($v["data"]);
		}
		$this->encodedPalette = $stream->getBuffer();
	}

	public function getBedrockKnownStates() : ?array{
		return $this->bedrockKnownStates;
	}
}