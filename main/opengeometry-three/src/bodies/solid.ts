import { OG_OPERATION_EXTRUDE, OG_OPERATION_SHELL } from '../constants/operations';
import { OGError } from '../errors';
import { call } from '../kernel/kernel-session';
import { flush } from '../rendering/geometry/geometry-scheduler';
import type {
  BooleanLineageResult, BooleanOccurrenceRevision, BooleanOperation,
} from '../dto/boolean-lineage';
import type { ShapeReport } from '../dto/boolean-report';
import type { ExtrusionReceipt } from '../dto/extrusion-receipt';
import type {
  HeightBounds, PlanRegion, PolyhedronEdit, PolyhedronEditResult, PolyhedronFace, PolyhedronShape,
} from '../dto/polyhedron';
import { bodyKey, currentRuntime, runtime } from '../runtime/runtime-state';
import { decodeBooleanLineage } from '../world-graph/boolean-lineage-codec';
import { decodeShapeReport, encode, scope } from '../world-graph/codec';
import { operationParams } from '../world-graph/operation-codec';
import { decodeExtrusionCreation } from '../world-graph/extrusion-receipt-codec';
import { creation, node, worldGraph } from '../world-graph/world-graph-client';
import { Body } from './body';
import { createBody, existingParams } from './body-factory';
import type { BodyOptions } from './body-options';
import {
  editSolid, heightBounds, planarVolume, planOutline, sectionAtHeight, solidFaces, storedPolyhedron,
} from './polyhedron-methods';
import type { SystemAssembly } from './system-assembly';
import { Wire } from './wire';

export class Solid extends Body {
  static createExtrusionWithReceipt(
    params: { profile: Wire; holes?: readonly Wire[]; distance: number },
    options: BodyOptions = {},
  ): { solid: Solid; receipt: ExtrusionReceipt } {
    const label = 'Solid.createExtrusionWithReceipt';
    const { graph, epoch, bodies } = runtime();
    const { profile } = params;
    const holes = params.holes ?? [];
    if (!Array.isArray(params.holes ?? [])) {
      throw new OGError('InvalidParameter', label, 'holes must be a list of wires');
    }
    for (const wire of [profile, ...holes]) {
      if (!(wire instanceof Wire)) throw new OGError('InvalidParameter', label, 'expected a wire');
      if (bodies.get(bodyKey(wire.handle, wire.generation)) !== wire) {
        throw new OGError('Disposed', label, 'wire belongs to a different runtime or was disposed');
      }
    }
    options.parent?.getPlacement();
    const operation = encode(operationParams(OG_OPERATION_EXTRUDE, params, label));
    const settings = encode({
      ogId: options.ogId, parent: options.parent?.ogId, plane: options.plane, bodyType: 'Solid',
    });
    const graphScope = call(label, (): unknown => graph.extrusionReceiptScope());
    const { ogId, receipt } = decodeExtrusionCreation(
      call(label, (): unknown => graph.createOperationWithExtrusionReceipt(operation, settings)), graphScope, label,
    );
    const output = { ogId, shapeId: receipt.shapeId, shapeRevision: receipt.shapeRevision };
    const occurrences = [output, ...receipt.rings].map(({ ogId: id, shapeId, shapeRevision }) => {
      const { handle, generation } = node(id, label);
      return { ogId: id, handle, generation, shapeId, shapeRevision };
    });
    const solid = new Solid('', existingParams(ogId), options);
    return {
      solid,
      receipt: {
        ...receipt,
        isCurrent: () => {
          const active = currentRuntime();
          if (active?.epoch !== epoch || active.graph !== graph) return false;
          return occurrences.every(({ ogId: id, handle, generation, shapeId, shapeRevision }) => {
            try {
              const live = node(id, label);
              return live.ogId === id && live.handle === handle && live.generation === generation
                && live.shapeId === shapeId && live.shapeRevision === shapeRevision;
            } catch (error) {
              if (error instanceof OGError && error.code === 'UnknownNode') return false;
              throw error;
            }
          });
        },
      },
    };
  }

  constructor(kind: string, params: Record<string, unknown>, options: BodyOptions = {}) {
    super(createBody(kind, params, options, 'Solid'), 'Solid', options);
    if (this.lastInfo.bodyType !== 'Solid') {
      throw new OGError('BodyTypeMismatch', 'Solid.constructor', 'expected Solid');
    }
  }
  operate(
    kind: string,
    options: { tools: Solid[]; instances?: 'all' } | { thickness: number; instances?: 'all' },
  ): void {
    this.check('Solid.operate');
    if (kind === OG_OPERATION_SHELL) {
      const thickness = 'thickness' in options ? options.thickness : Number.NaN;
      call('Solid.operate', () => worldGraph().shell(this.ogId, thickness, scope(options)));
    } else {
      const tools = 'tools' in options ? options.tools : [];
      call('Solid.operate', () => worldGraph().operate(
        this.ogId, encode(kind), encode(tools.map((tool) => tool.ogId)), scope(options),
      ));
    }
    flush();
  }
  operateWithLineage(
    kind: BooleanOperation,
    options: { tools: readonly Solid[]; instances?: 'all' },
  ): BooleanLineageResult {
    const label = 'Solid.operateWithLineage';
    this.check(label);
    const { graph, epoch, bodies } = runtime();
    const tools = options.tools;
    if (!Array.isArray(tools)) throw new OGError('InvalidParameter', label, 'tools must be a list of solids');
    const toolIds: string[] = [];
    for (const tool of tools) {
      if (!(tool instanceof Solid)) throw new OGError('InvalidParameter', label, 'expected a solid');
      if (bodies.get(bodyKey(tool.handle, tool.generation)) !== tool) {
        throw new OGError('Disposed', label, 'tool belongs to a different runtime or was disposed');
      }
      toolIds.push(tool.ogId);
    }
    const graphScope = call(label, (): unknown => graph.extrusionReceiptScope());
    const packet = call(label, (): unknown => graph.operateWithLineage(
      this.ogId, encode(kind), encode(toolIds), scope(options),
    ));
    flush();
    const lineage = decodeBooleanLineage(packet, graphScope, label);
    if (lineage.receipt === null) return { receipt: null, unavailable: lineage.unavailable };
    const output = { ...lineage.receipt.output };
    const sources = lineage.receipt.inputs.map(({ ogId, handle, generation, shapeId, shapeRevision }) => ({
      ogId, handle, generation, shapeId, shapeRevision,
    }));
    const isCurrent = (): boolean => currentRuntime()?.epoch === epoch && currentOccurrence(output, label);
    return {
      receipt: {
        ...lineage.receipt,
        isCurrent,
        isSourceCurrent: (slot) => {
          const source = sources[slot === 'stock' ? 0 : slot.tool + 1];
          return source !== undefined && isCurrent() && currentOccurrence(source, label);
        },
      },
      unavailable: null,
    };
  }
  getReport(): ShapeReport | null {
    this.check('Solid.getReport');
    return decodeShapeReport(call('Solid.getReport', () => worldGraph().report(this.ogId)), 'Solid.getReport');
  }
  getPolyhedron(): PolyhedronShape | null {
    this.check('Solid.getPolyhedron');
    return storedPolyhedron(this.ogId);
  }
  editPolyhedron(edit: PolyhedronEdit, options: { instances?: 'all' } = {}): PolyhedronEditResult {
    this.check('Solid.editPolyhedron');
    const result = editSolid(this.ogId, edit, options);
    flush();
    return result;
  }
  sectionAtHeight(height: number): PlanRegion[] {
    this.check('Solid.sectionAtHeight');
    return sectionAtHeight(this.ogId, height);
  }
  planOutline(): PlanRegion[] {
    this.check('Solid.planOutline');
    return planOutline(this.ogId);
  }
  heightBounds(): HeightBounds {
    this.check('Solid.heightBounds');
    return heightBounds(this.ogId);
  }
  planarVolume(): number {
    this.check('Solid.planarVolume');
    return planarVolume(this.ogId);
  }
  polyhedronFaces(): PolyhedronFace[] {
    this.check('Solid.polyhedronFaces');
    return solidFaces(this.ogId);
  }
  instance(options: { ogId?: string; parent?: SystemAssembly } = {}): Solid {
    this.check('Solid.instance');
    const ogId = creation(call('Solid.instance', () => worldGraph().instance(
      this.ogId, encode({ ogId: options.ogId, parent: options.parent?.ogId }),
    )), 'Solid.instance');
    return new Solid('', existingParams(ogId));
  }
  duplicate(options: { ogId?: string; parent?: SystemAssembly } = {}): Solid {
    this.check('Solid.duplicate');
    const ogId = creation(call('Solid.duplicate', () => worldGraph().duplicate(
      this.ogId, encode({ ogId: options.ogId, parent: options.parent?.ogId }),
    )), 'Solid.duplicate');
    return new Solid('', existingParams(ogId));
  }
}


function currentOccurrence(
  { ogId, handle, generation, shapeId, shapeRevision }: BooleanOccurrenceRevision,
  label: string,
): boolean {
  try {
    const live = node(ogId, label);
    return live.handle === handle && live.generation === generation
      && live.shapeId === shapeId && live.shapeRevision === shapeRevision;
  } catch (error) {
    if (error instanceof OGError && error.code === 'UnknownNode') return false;
    throw error;
  }
}
