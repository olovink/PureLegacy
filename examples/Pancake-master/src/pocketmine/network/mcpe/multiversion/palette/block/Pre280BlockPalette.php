<?php

declare(strict_types=1);

namespace pocketmine\network\mcpe\multiversion\palette\block;

use pocketmine\block\BlockIds;
use pocketmine\nbt\NBT;
use pocketmine\nbt\NetworkLittleEndianNBTStream;
use pocketmine\nbt\tag\CompoundTag;
use pocketmine\nbt\tag\ListTag;
use pocketmine\network\mcpe\NetworkBinaryStream;
use pocketmine\network\mcpe\protocol\ProtocolInfo;
use pocketmine\network\mcpe\multiversion\palette\util\PaletteUtils;
use Symfony\Component\Filesystem\Path;
use const pocketmine\RESOURCE_PATH;

class Pre280BlockPalette implements IBlockPalette{

	protected array $legacyToRuntimeMap = [];
	protected array $runtimeToLegacyMap = [];
    protected ?string $encodedPalette = null;
	protected int $lastRuntimeId = 0;

    public function __construct(
        protected readonly int $protocolVersion
    ) {}

    public function init() : void{
		/** @var mixed[] $runtimeIdMap */
		$runtimeIdMap = $this->getRuntimeIdMap();

		foreach($runtimeIdMap as $obj){
			$this->registerMapping($obj["runtimeID"], $obj["id"], $obj["data"]);
		}

		$stream = new NetworkBinaryStream();
		$stream->putUnsignedVarInt(count($runtimeIdMap));
		foreach($runtimeIdMap as $v){
			$stream->putString($v["name"]);
			$stream->putLShort($v["data"]);
		}
		$this->encodedPalette = $stream->getBuffer();
	}

	protected function readDataForProtocol(string $format) : ?string{
		for ($i = $this->protocolVersion; $i >= ProtocolInfo::PROTOCOL_220; --$i) {
			if (is_file($path = sprintf($format, $i))) {
				return file_get_contents($path);
			}
		}

		return null;
	}

	protected function getRuntimeIdMap() : ?array{
		$file = $this->readDataForProtocol(Path::join(RESOURCE_PATH, "vanilla/palette/%d/BlockPalette.json"));

		return $file !== null ? json_decode($file, true) : null;
	}

    protected function registerMapping(int $staticRuntimeId, int $legacyId, int $legacyMeta) : void{
		$this->legacyToRuntimeMap[($legacyId << 4) | $legacyMeta] = $staticRuntimeId;
		$this->runtimeToLegacyMap[$staticRuntimeId] = ($legacyId << 4) | $legacyMeta;
        $this->lastRuntimeId = max($this->lastRuntimeId, $staticRuntimeId);
	}

	public function getEncodedPalette() : ?string{
		return $this->encodedPalette;
	}

    public function toStaticRuntimeId(int $id, int $meta = 0) : int{
		if($id === BlockIds::AIR){
			//TODO: HACK! (weird air blocks with non-zero damage values shouldn't turn into update! blocks)
			$meta = 0;
		}

		$index = ($id << 4) | $meta;
		if(!isset($this->legacyToRuntimeMap[$index])){
			$this->registerMapping($rtId = ++$this->$lastRuntimeId, $id, $meta);
			return $rtId;
		}

		return $this->legacyToRuntimeMap[$index];
    }

    public function fromStaticRuntimeId(int $runtimeId) : array{
        $v = $this->runtimeToLegacyMap[$runtimeId] ?? null;

        return $v !== null ? [$v >> 4, $v & 0xf] : [0, 0];
    }

    public function getProtocolVersion() : int{
        return $this->protocolVersion;
    }
}