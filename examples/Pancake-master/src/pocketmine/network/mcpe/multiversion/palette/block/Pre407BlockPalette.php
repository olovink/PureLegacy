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

class Pre407BlockPalette extends Pre370BlockPalette{

    public function init() : void{
        $tag = (new NetworkLittleEndianNBTStream())->read($this->getRequiredBlockStates());
		if(!($tag instanceof ListTag) or $tag->getTagType() !== NBT::TAG_Compound){ //this is a little redundant currently, but good for auto complete and makes phpstan happy
			throw new \RuntimeException("Invalid blockstates table, expected TAG_List<TAG_Compound> root");
		}

		/** @var CompoundTag[] $list */
		$list = $tag->getValue();
		$this->bedrockKnownStates = PaletteUtils::randomizeTable($list);
		$this->encodedPalette = (new NetworkLittleEndianNBTStream())->write(new ListTag("", $this->bedrockKnownStates));

        $this->setupLegacyMappings();
    }

    protected function setupLegacyMappings() : void{
        $legacyIdMap = $this->getLegacyIdMap();
		$legacyStateMap = (new NetworkLittleEndianNBTStream())->read($this->getLegacyStateMap(R12ToCurrentBlockMapEntry::FILE_NBT));
		if(!($legacyStateMap instanceof ListTag) or $legacyStateMap->getTagType() !== NBT::TAG_Compound){
			throw new \RuntimeException("Invalid legacy states mapping table, expected TAG_List<TAG_Compound> root");
		}

		/**
		 * @var int[][] $idToStatesMap string id -> int[] list of candidate state indices
		 */
		$idToStatesMap = [];
		foreach($this->bedrockKnownStates as $k => $state){
			$idToStatesMap[$state->getCompoundTag("block")->getString("name")][] = $k;
		}
		/** @var CompoundTag $pair */
		foreach($legacyStateMap as $pair){
			$oldState = $pair->getCompoundTag("old");
			$id = $legacyIdMap[$oldState->getString("name")];
			$data = $oldState->getShort("val");
			if($data > 15){
				//we can't handle metadata with more than 4 bits
				continue;
			}
			$mappedState = $pair->getCompoundTag("new");

			//TODO HACK: idiotic NBT compare behaviour on 3.x compares keys which are stored by values
			$mappedState->setName("block");
			$mappedName = $mappedState->getString("name");
			if(!isset($idToStatesMap[$mappedName])){
				throw new \RuntimeException("Mapped new state does not appear in network table");
			}
			foreach($idToStatesMap[$mappedName] as $k){
				$networkState = $this->bedrockKnownStates[$k];
				if($mappedState->equals($networkState->getCompoundTag("block"))){
					$this->registerMapping($k, $id, $data);
					continue 2;
				}
			}
			throw new \RuntimeException("Mapped new state does not appear in network table");
		}
	}

	protected function getRequiredBlockStates() : ?string{
		return $this->readDataForProtocol(Path::join(RESOURCE_PATH, "vanilla/palette/%d/required_block_states.nbt"));
	}

	protected function getLegacyStateMap(string $fileExt) : ?string{
		return $this->readDataForProtocol(Path::join(RESOURCE_PATH, "vanilla/palette/%d/r12_to_current_block_map." . $fileExt));
	}
}